//! A window with the controls of `parton-ui`.
//!
//! Run it with `cargo run -p parton-ui --example controls`. It looks like the rest of Windows. Add
//! `-- light`, `-- dark` or `-- contrast` for one look, and `flowing` at the end to see parts that move
//! leave a drop behind.

use std::cell::RefCell;
use std::rc::Rc;

use parton_ui::{
    Button, Checkbox, Event, Field, Group, Host, Icon, Image, Label, Menu, Picker, Picture,
    Progress, Slider, Switch, Theme, Ui,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, IDC_ARROW, LoadCursorW,
    PostQuitMessage, RegisterClassW, SW_SHOWDEFAULT, ShowWindow, WINDOW_EX_STYLE, WM_DESTROY,
    WNDCLASSW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{Result, w};

const LANGUAGES: [&str; 6] = [
    "English",
    "Tiếng Việt",
    "日本語",
    "中文（简体）",
    "한국어",
    "Français",
];

#[derive(Clone, Copy, PartialEq)]
enum Id {
    Settings,
    Tasks,
    States,
    Page,
    Name,
    Language,
    System,
    Light,
    Dark,
    Remind,
    Startup,
    TextSize,
    Pinyin,
    Save,
    Cancel,
    Password,
    Note,
    Off,
    List,
    /// The box in a row of the list.
    Done(usize),
    NewTask,
    Add,
    Delete,
}

struct Task {
    text: String,
    when: &'static str,
    done: bool,
}

struct App {
    hwnd: HWND,
    host: Rc<Host<Id>>,
    hills: Image,
    page: Id,
    /// One of `LANGUAGES`.
    language: usize,
    /// System, Light or Dark.
    look: Id,
    remind: bool,
    startup: bool,
    pinyin: bool,
    /// In percent.
    text_size: f64,
    /// There is something to save.
    changed: bool,
    tasks: Vec<Task>,
    /// The chosen one.
    task: Option<usize>,
}

thread_local! {
    /// For the window procedure.
    static HOST: RefCell<Option<Rc<Host<Id>>>> = const { RefCell::new(None) };
}

impl App {
    fn new(hwnd: HWND) -> Result<Self> {
        let host = Rc::new(Host::new(hwnd.0)?);
        HOST.set(Some(host.clone()));
        let app = Self {
            hwnd,
            host,
            // twice as large as it is shown, for a screen at 200%
            hills: Image::read(include_bytes!("hills.png"), 192)?,
            language: 1,
            page: Id::Settings,
            look: Id::System,
            remind: true,
            startup: false,
            pinyin: true,
            text_size: 100.0,
            changed: true,
            tasks: tasks(),
            task: Some(1),
        };
        app.host.set_text(&Id::Name, "Nguyễn Minh Ánh");
        app.follow_theme();
        Ok(app)
    }

    /// What is in the window now.
    fn content(&self, ui: &Ui<Id>) -> Group<Id> {
        let title = match self.page {
            Id::Tasks => "Tasks",
            Id::States => "States",
            _ => "Settings",
        };
        let pages = Picker::new("Pages", self.page)
            .choice(Id::Settings, "Settings")
            .choice(Id::Tasks, "Tasks")
            .choice(Id::States, "States");
        let head = Group::row()
            .with(Label::new(title).title().fill())
            .with(pages);
        let page = match self.page {
            // the list scrolls by itself
            Id::Tasks => self.tasks(ui),
            Id::States => self.states().scroll(Id::Page),
            _ => self.settings().scroll(Id::Page),
        };
        let page = page.padding(20.0).padding_y(6.0).gap(12.0);
        Group::column()
            .gap(0.0)
            .with(Group::column().padding(20.0).padding_y(12.0).with(head))
            .with(page)
    }

    fn settings(&self) -> Group<Id> {
        let language = Menu::new(Id::Language, "Language", Some(self.language));
        let language = LANGUAGES.into_iter().fold(language, Menu::choice);
        let you = Group::column()
            .card()
            .gap(14.0)
            .with(row("Display name").with(Field::new(Id::Name, "Display name")))
            .with(row("Language").with(language))
            .with(
                row("Theme").with(
                    Picker::new("Theme", self.look)
                        .choice(Id::System, "System")
                        .choice(Id::Light, "Light")
                        .choice(Id::Dark, "Dark"),
                ),
            );
        let remind =
            "Nhắc tôi ôn lại những từ đã lưu hôm qua, kể cả khi đang mở ứng dụng toàn màn hình";
        let remind = Group::row()
            .gap(16.0)
            .with(
                Group::column()
                    .gap(0.0)
                    .fill()
                    .with(Label::new(remind))
                    .with(Label::new("Every day at 20:30").small().quiet()),
            )
            .with(Switch::new(Id::Remind, "Remind me", self.remind));
        let size = Slider::new(Id::TextSize, "Text size", self.text_size)
            .range(80.0, 200.0)
            .step(1.0)
            .text(format!("{}%", self.text_size));
        let size = Group::column()
            .gap(0.0)
            .with(Label::new("Text size"))
            .with(size);
        let words = Group::column()
            .card()
            .gap(14.0)
            .with(remind)
            .with(row("Start with Windows").with(Switch::new(
                Id::Startup,
                "Start with Windows",
                self.startup,
            )))
            .with(size)
            .with(Checkbox::new(
                Id::Pinyin,
                "Show pinyin above 汉字",
                self.pinyin,
            ));
        let download = Group::column()
            .card()
            .gap(9.0)
            .with(row("Downloading dictionary").with(Label::new("31 of 50 MB").small().quiet()))
            .with(Progress::new("Downloading dictionary", 0.62));
        let actions = Group::row()
            .gap(10.0)
            .with(
                Button::new(Id::Save, "Save changes")
                    .tip("Ctrl+S in most apps")
                    .main()
                    .enabled(self.changed),
            )
            .with(Button::new(Id::Cancel, "Cancel"));
        Group::column()
            .with(you)
            .with(words)
            .with(download)
            .with(actions)
    }

    fn tasks(&self, ui: &Ui<Id>) -> Group<Id> {
        let add = Group::row()
            .gap(10.0)
            .with(Field::new(Id::NewTask, "New task").hint("New task"))
            .with(Button::new(Id::Add, "Add").icon(Icon::ADD).main());
        let list = ui.list(Id::List, self.tasks.len(), 42.0, |at| {
            let task = &self.tasks[at];
            let done = Checkbox::new(Id::Done(at), &*task.text, task.done);
            Group::row()
                .padding(10.0)
                .padding_y(0.0)
                .with(Group::row().fill().with(done))
                .with(Label::new(task.when).small().quiet())
        });
        let list = Group::column()
            .card()
            .padding(6.0)
            .with(list.chosen("Tasks", self.task));
        let done = self.tasks.iter().filter(|task| task.done).count();
        let count = format!("{} tasks, {done} done", self.tasks.len());
        let below = Group::row()
            .with(Label::new(count).small().quiet().fill())
            .with(
                Button::only_icon(Id::Delete, Icon::DELETE, "Delete").enabled(self.task.is_some()),
            );
        Group::column().with(add).with(list).with(below)
    }

    fn add_task(&mut self) {
        let text = self.host.text(&Id::NewTask);
        if text.trim().is_empty() {
            return;
        }
        self.host.set_text(&Id::NewTask, "");
        let task = Task {
            text,
            when: "Now",
            done: false,
        };
        self.tasks.insert(0, task);
        self.task = Some(0);
    }

    fn delete_task(&mut self) {
        if let Some(at) = self.task {
            self.tasks.remove(at);
            self.task = self.tasks.len().checked_sub(1).map(|last| at.min(last));
        }
    }

    /// What the other pages have no use for.
    fn states(&self) -> Group<Id> {
        let write = Group::column()
            .card()
            .gap(14.0)
            .with(
                Field::new(Id::Password, "Password")
                    .hint("Password")
                    .password(),
            )
            .with(Field::new(Id::Note, "Note").hint("Note").lines(3))
            .with(Field::new(Id::Off, "Off").hint("Off").enabled(false));
        let off = Group::row()
            .card()
            .gap(18.0)
            .with(Button::new(Id::Save, "Disabled").enabled(false))
            .with(Switch::new(Id::Remind, "Disabled", true).enabled(false))
            .with(Checkbox::new(Id::Pinyin, "Disabled", false).enabled(false));
        let words = Group::column()
            .fill()
            .gap(4.0)
            .with(Label::new("Buổi sáng trên đồi"))
            .with(Label::new("hills.png, 360 × 240").small().quiet());
        let hills = Picture::new(&self.hills, 96.0, 64.0).round(8.0);
        let face = Picture::new(&self.hills, 48.0, 48.0).crop().round(24.0);
        let pictures = Group::row()
            .card()
            .gap(14.0)
            .with(hills.name("Hills in the morning"))
            .with(words)
            .with(face);
        let search = Group::column()
            .card()
            .gap(9.0)
            .with(Label::new("Looking for other devices"))
            .with(Progress::endless("Looking for other devices"));
        Group::column()
            .with(write)
            .with(off)
            .with(pictures)
            .with(search)
    }

    fn follow_theme(&self) {
        let (look, larger) = (self.look, self.text_size as f32 / 100.0);
        self.host.set_theme(move || {
            let theme = match look {
                Id::Light => Theme::light(),
                Id::Dark => Theme::dark(),
                _ => theme(),
            };
            Theme {
                font_size: theme.font_size * larger,
                small_size: theme.small_size * larger,
                title_size: theme.title_size * larger,
                flowing: std::env::args().next_back().as_deref() == Some("flowing"),
                ..theme
            }
        });
    }

    fn handle(&mut self, event: Event<Id>) {
        match event {
            Event::Clicked(id) => self.clicked(id),
            Event::Value(_, value) => {
                self.text_size = value;
                self.changed = true;
                self.follow_theme();
            }
            Event::Row(Id::Language, row) => {
                self.language = row;
                self.changed = true;
            }
            Event::Row(_, row) => self.task = Some(row),
            Event::Typed(_) => self.changed = true,
            Event::Entered(Id::NewTask) => self.clicked(Id::Add),
            Event::Entered(_) => self.clicked(Id::Save),
            _ => {}
        }
    }

    fn clicked(&mut self, id: Id) {
        self.changed |= !matches!(id, Id::Settings | Id::Tasks | Id::States);
        match id {
            Id::Remind => self.remind = !self.remind,
            Id::Startup => self.startup = !self.startup,
            Id::Pinyin => self.pinyin = !self.pinyin,
            Id::System | Id::Light | Id::Dark => {
                self.look = id;
                self.follow_theme();
            }
            Id::Save => self.changed = false,
            Id::Cancel => {
                let _ = unsafe { DestroyWindow(self.hwnd) };
            }
            Id::Settings | Id::Tasks | Id::States => self.page = id,
            Id::Done(at) => self.tasks[at].done = !self.tasks[at].done,
            // Enter or the space bar in the list
            Id::List => {
                if let Some(task) = self.task {
                    self.tasks[task].done = !self.tasks[task].done;
                }
            }
            Id::Add => self.add_task(),
            Id::Delete => self.delete_task(),
            // The user let go of the slider. An app can save the value now.
            _ => {}
        }
    }
}

/// Far more than the window can show.
fn tasks() -> Vec<Task> {
    let some = [
        ("Ôn 20 từ tiếng Trung", "20:30"),
        ("Reply to Ana about the invoice", "Today"),
        ("聞き取りの練習", "Today"),
        ("Back up the photos", "Tue"),
        ("Đặt vé tàu về quê", "Wed"),
        ("Read the chapter about springs", "Fri"),
    ];
    let task = |(at, (text, when)): (usize, &(&str, &'static str))| Task {
        text: format!("{}. {text}", at + 1),
        when,
        done: at % 6 == 2,
    };
    some.iter()
        .cycle()
        .take(1000)
        .enumerate()
        .map(task)
        .collect()
}

fn theme() -> Theme {
    match std::env::args().nth(1).as_deref() {
        Some("light") => Theme::light(),
        Some("dark") => Theme::dark(),
        Some("contrast") => Theme::contrast(),
        _ => Theme::system(),
    }
}

/// What it is about, and at the right edge what comes next.
fn row(text: &str) -> Group<Id> {
    Group::row().gap(16.0).with(Label::new(text).fill())
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let host = HOST.with_borrow(Clone::clone);
    if let Some(answer) = host.and_then(|host| unsafe { host.message(msg, wparam.0, lparam.0) }) {
        return LRESULT(answer);
    }
    match msg {
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

fn main() -> Result<()> {
    let hwnd = window()?;
    let mut app = App::new(hwnd)?;
    app.host.show(|ui| app.content(ui));
    let _ = unsafe { ShowWindow(hwnd, SW_SHOWDEFAULT) };
    while let Some(event) = app.host.next_event()? {
        app.handle(event);
        app.host.show(|ui| app.content(ui));
    }
    Ok(())
}

fn window() -> Result<HWND> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("PartonControlsExample"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let scale = GetDpiForSystem() as f32 / 96.0;
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            w!("Parton controls"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            (496.0 * scale) as i32,
            (701.0 * scale) as i32,
            None,
            None,
            Some(instance),
            None,
        )
    }
}
