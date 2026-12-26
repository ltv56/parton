//! A window with the controls of `parton-ui`.
//!
//! Run it with `cargo run -p parton-ui --example controls`. It looks like the rest of Windows. Add
//! `-- light`, `-- dark` or `-- contrast` for one look, and `flowing` at the end to see parts that move
//! leave a drop behind.

use std::cell::RefCell;
use std::time::Instant;

use parton::{FrameTimer, Surface};
use parton_ui::{
    Accessibility, Button, Checkbox, Field, FieldEvent, Fields, Group, Icon, Image, Key, Label,
    Menu, Menus, Picker, Picture, Progress, Slider, Switch, Theme, Ui,
};
use windows::Win32::Foundation::{
    HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, HDC, InvalidateRect, PAINTSTRUCT, ScreenToClient,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetDpiForWindow,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VIRTUAL_KEY, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN,
    VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, GetClientRect, IDC_ARROW, IsIconic, IsWindowVisible, IsZoomed, LoadCursorW,
    MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW,
    PostQuitMessage, QS_ALLINPUT, RegisterClassW, SW_SHOWDEFAULT, SWP_NOACTIVATE, SWP_NOZORDER,
    SetWindowPos, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CAPTURECHANGED,
    WM_CHAR, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_GETOBJECT, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_QUIT, WM_SETFOCUS,
    WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{BOOL, Result, w};

const LANGUAGES: [&str; 6] = [
    "English",
    "Tiếng Việt",
    "日本語",
    "中文（简体）",
    "한국어",
    "Français",
];

/// A screen reader wants to use a control.
const ASKED: u32 = WM_APP;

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
    surface: Surface,
    ui: Ui<Id>,
    accessibility: Accessibility,
    fields: Fields<Id>,
    menus: Menus<Id>,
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
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

impl App {
    fn new(hwnd: HWND) -> Result<Self> {
        let dpi = unsafe { GetDpiForWindow(hwnd) } as f32;
        let mut app = Self {
            surface: Surface::new(dpi)?,
            ui: Ui::new(theme()),
            accessibility: Accessibility::new(hwnd.0, ASKED),
            fields: Fields::new(hwnd.0),
            menus: Menus::new(hwnd.0),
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
        app.fields.set_text(&Id::Name, "Nguyễn Minh Ánh");
        app.show();
        Ok(app)
    }

    /// Says what is in the window, now that something changed.
    fn show(&mut self) {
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
            Id::Tasks => self.tasks(),
            Id::States => self.states().scroll(Id::Page),
            _ => self.settings().scroll(Id::Page),
        };
        let page = page.padding(20.0).padding_y(6.0).gap(12.0);
        let window = Group::column()
            .gap(0.0)
            .with(Group::column().padding(20.0).padding_y(12.0).with(head))
            .with(page);
        self.ui.show(window, Instant::now());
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

    fn tasks(&self) -> Group<Id> {
        let add = Group::row()
            .gap(10.0)
            .with(Field::new(Id::NewTask, "New task").hint("New task"))
            .with(Button::new(Id::Add, "Add").icon(Icon::ADD).main());
        let list = self.ui.list(Id::List, self.tasks.len(), 42.0, |at| {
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
        let text = self.fields.text(&Id::NewTask);
        if text.trim().is_empty() {
            return;
        }
        self.fields.set_text(&Id::NewTask, "");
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
        Group::column().with(write).with(off).with(pictures)
    }

    fn paint(&mut self, hwnd: HWND, hdc: HDC, part: RECT) -> Result<()> {
        let mut client = RECT::default();
        unsafe { GetClientRect(hwnd, &mut client)? };
        let (width, height) = (client.right as u32, client.bottom as u32);
        // Here it can't be forgotten, and the same size again costs nothing.
        let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
        let size = (width as f32 / scale, height as f32 / scale);
        self.ui.set_size(size, Instant::now());
        let window = self.ui.theme().window;
        let background = D2D1_COLOR_F {
            r: window.red,
            g: window.green,
            b: window.blue,
            a: 1.0,
        };
        if part.right <= part.left || part.bottom <= part.top {
            return Ok(());
        }
        let part = [part.left, part.top, part.right, part.bottom];
        self.surface.draw_part(hdc.0, part, |frame| {
            let target: &ID2D1DCRenderTarget = frame.as_interface();
            unsafe { target.Clear(Some(&background)) };
            self.ui.draw(frame, Instant::now())
        })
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

/// Also at the start: Windows draws the title bar light until it hears otherwise.
fn follow_theme(hwnd: HWND) {
    let dark = with_app(|app| {
        let theme = match app.look {
            Id::Light => Theme::light(),
            Id::Dark => Theme::dark(),
            _ => theme(),
        };
        let larger = app.text_size as f32 / 100.0;
        let theme = Theme {
            font_size: theme.font_size * larger,
            small_size: theme.small_size * larger,
            title_size: theme.title_size * larger,
            flowing: std::env::args().next_back().as_deref() == Some("flowing"),
            ..theme
        };
        app.ui.set_theme(theme, Instant::now());
        app.show();
        app.ui.theme().is_dark()
    });
    if let Some(dark) = dark {
        let dark = BOOL::from(dark);
        let size = size_of::<BOOL>() as u32;
        let from = (&raw const dark).cast();
        // Windows 10 before 2004 does not know it. Then the title bar stays light.
        let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, from, size) };
    }
}

/// What it is about, and at the right edge what comes next.
fn row(text: &str) -> Group<Id> {
    Group::row().gap(16.0).with(Label::new(text).fill())
}

/// None before the window is ready. Don't call anything in `change` that sends a window message, or it
/// comes back here while the app is borrowed.
fn with_app<R>(change: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with_borrow_mut(|app| app.as_mut().map(change))
}

fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    if let Some(Err(e)) = with_app(|app| app.paint(hwnd, hdc, ps.rcPaint)) {
        eprintln!("paint failed: {e}");
    }
    let _ = unsafe { EndPaint(hwnd, &ps) };
    // The size may be new, and while the user drags the edge of the window the loop below does not run.
    place_fields();
}

fn place_fields() {
    if let Some(changes) = with_app(|app| app.fields.update(&mut app.ui)).flatten() {
        changes.apply();
    }
}

/// What the user moved or chose since the last time.
fn take_new(hwnd: HWND) {
    if let Some((_, value)) = with_app(|app| app.ui.new_value()).flatten() {
        with_app(|app| {
            app.text_size = value;
            app.changed = true;
        });
        follow_theme(hwnd);
    }
    if let Some((id, row)) = with_app(|app| app.ui.new_row()).flatten() {
        with_app(|app| {
            if id == Id::Language {
                app.language = row;
                app.changed = true;
            } else {
                app.task = Some(row);
            }
            app.show();
        });
    }
}

fn clicked(hwnd: HWND, id: Id) {
    // the click may be for a row that was chosen just before
    take_new(hwnd);
    let change = |app: &mut App| {
        app.changed |= !matches!(id, Id::Settings | Id::Tasks | Id::States);
        match id {
            Id::Remind => app.remind = !app.remind,
            Id::Startup => app.startup = !app.startup,
            Id::Pinyin => app.pinyin = !app.pinyin,
            Id::System | Id::Light | Id::Dark => app.look = id,
            Id::Save => app.changed = false,
            Id::Settings | Id::Tasks | Id::States => app.page = id,
            Id::Done(at) => app.tasks[at].done = !app.tasks[at].done,
            // Enter or the space bar in the list
            Id::List => {
                if let Some(task) = app.task {
                    app.tasks[task].done = !app.tasks[task].done;
                }
            }
            Id::Add => app.add_task(),
            Id::Delete => app.delete_task(),
            // The user let go of the slider. An app can save the value now.
            _ => {}
        }
        app.show();
    };
    if id == Id::Cancel {
        let _ = unsafe { DestroyWindow(hwnd) };
        return;
    }
    with_app(change);
    follow_theme(hwnd);
}

/// Returns false for a key that nothing here wants.
fn key(hwnd: HWND, key: VIRTUAL_KEY, repeated: bool) -> bool {
    let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
    match key {
        VK_TAB => {
            with_app(|app| app.ui.focus_next(shift));
        }
        // a key that stays down clicks once
        VK_RETURN | VK_SPACE if repeated => {}
        VK_RETURN | VK_SPACE => {
            if let Some(id) = with_app(|app| app.ui.press_focused(Instant::now())).flatten() {
                clicked(hwnd, id);
            }
        }
        VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END => {
            let key = match key {
                VK_LEFT => Key::Left,
                VK_RIGHT => Key::Right,
                VK_UP => Key::Up,
                VK_DOWN => Key::Down,
                VK_PRIOR => Key::PageUp,
                VK_NEXT => Key::PageDown,
                VK_HOME => Key::Home,
                _ => Key::End,
            };
            if let Some(id) = with_app(|app| app.ui.key(key)).flatten() {
                clicked(hwnd, id);
            }
        }
        VK_ESCAPE => {
            return with_app(|app| app.ui.escape(Instant::now())) == Some(true);
        }
        _ => return false,
    }
    true
}

fn mouse(hwnd: HWND, msg: u32, lparam: LPARAM) {
    let now = Instant::now();
    let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
    let part = |shift: u32| f32::from((lparam.0 >> shift) as i16) / scale;
    let at = (part(0), part(16));
    match msg {
        WM_MOUSEMOVE => {
            with_app(|app| app.ui.mouse_moved(Some(at), now));
            // it has to be asked for again after every WM_MOUSELEAVE
            let mut leave = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = unsafe { TrackMouseEvent(&mut leave) };
        }
        WM_MOUSELEAVE => {
            with_app(|app| app.ui.mouse_moved(None, now));
        }
        WM_LBUTTONDOWN => {
            if with_app(|app| app.ui.mouse_down(at, now)) == Some(true) {
                unsafe { SetCapture(hwnd) };
            }
        }
        WM_LBUTTONUP => {
            let id = with_app(|app| app.ui.mouse_up(at, now)).flatten();
            let _ = unsafe { ReleaseCapture() };
            if let Some(id) = id {
                clicked(hwnd, id);
            }
        }
        _ => {
            with_app(|app| app.ui.mouse_lost(now));
        }
    }
}

fn dpi_changed(hwnd: HWND, dpi: f32, suggested: RECT) {
    if let Some(Err(e)) = with_app(|app| app.surface.set_dpi(dpi)) {
        eprintln!("DPI change failed: {e}");
    }
    unsafe {
        // The suggested rectangle is for the restored size, so it would shrink a maximized window.
        if !IsZoomed(hwnd).as_bool() {
            let _ = SetWindowPos(
                hwnd,
                None,
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => paint(hwnd),
        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_CAPTURECHANGED => {
            mouse(hwnd, msg, lparam);
        }
        WM_MOUSEWHEEL => {
            let place = |shift: u32| i32::from((lparam.0 >> shift) as i16);
            let mut at = POINT {
                x: place(0),
                y: place(16),
            };
            let _ = unsafe { ScreenToClient(hwnd, &mut at) };
            let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
            let (at, turned) = (
                (at.x as f32 / scale, at.y as f32 / scale),
                (wparam.0 >> 16) as i16,
            );
            with_app(|app| app.ui.mouse_wheel(at, turned, Instant::now()));
        }
        WM_KEYDOWN => {
            let repeated = lparam.0 & 1 << 30 != 0;
            if !key(hwnd, VIRTUAL_KEY(wparam.0 as u16), repeated) {
                return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            }
        }
        WM_CHAR => {
            if let Some(letter) = char::from_u32(wparam.0 as u32) {
                with_app(|app| app.ui.letter(letter, Instant::now()));
            }
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            with_app(|app| app.ui.set_active(msg == WM_SETFOCUS));
        }
        WM_GETOBJECT => {
            let answer = with_app(|app| app.accessibility.answer(&app.ui, wparam.0, lparam.0));
            return match answer.flatten() {
                Some(answer) => LRESULT(answer.send()),
                None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
            };
        }
        ASKED => {
            let id = with_app(|app| app.ui.asked(wparam.0, lparam.0, Instant::now())).flatten();
            if let Some(id) = id {
                clicked(hwnd, id);
            }
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => follow_theme(hwnd),
        WM_DPICHANGED => {
            let dpi = (wparam.0 & 0xFFFF) as f32;
            let suggested = unsafe { *(lparam.0 as *const RECT) };
            dpi_changed(hwnd, dpi, suggested);
        }
        // every frame covers the whole window
        WM_ERASEBKGND => return LRESULT(1),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

/// Draws while something changes, and sleeps when nothing does.
fn run(hwnd: HWND) -> Result<()> {
    let timer = FrameTimer::new()?;
    // The frame that the loop waits for. It stays when a message comes first.
    let mut frame = None;
    loop {
        // Here and not after every message: a mouse sends many of them while it moves the slider.
        let changes = with_app(|app| app.menus.update(&mut app.ui, Instant::now())).flatten();
        if let Some(changes) = changes {
            changes.apply()?;
        }
        take_new(hwnd);
        place_fields();
        while let Some((id, event)) = with_app(|app| app.fields.event()).flatten() {
            with_app(|app| {
                app.changed = true;
                app.show();
            });
            if event == FieldEvent::Entered {
                let button = if id == Id::NewTask { Id::Add } else { Id::Save };
                clicked(hwnd, button);
            }
        }
        let events = with_app(|app| app.accessibility.update(&app.ui)).flatten();
        if let Some(events) = events {
            events.raise();
        }
        // nobody sees a minimized window, and it gets no WM_PAINT
        let seen = unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() };
        let wait = with_app(|app| {
            let wait = app.ui.tick(Instant::now());
            if app.ui.wants_rows() {
                app.show();
            }
            wait
        });
        let wait = wait.flatten();
        // rounded up, or it would ask a few times just before
        let wait = wait.map_or(u32::MAX, |wait| wait.as_millis() as u32 + 1);
        let wanted = with_app(|app| app.ui.needs_frame() || app.menus.needs_frame()) == Some(true);
        if seen && wanted && frame.is_none() {
            frame = Some(HANDLE(timer.next_frame()?));
        }
        let handles = frame.as_slice();
        let woken = unsafe {
            MsgWaitForMultipleObjectsEx(Some(handles), wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        if frame.is_some() && woken == WAIT_OBJECT_0 {
            frame = None;
            let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
            if let Some(Some([left, top, right, bottom])) = with_app(|app| app.ui.stale(scale)) {
                let part = RECT {
                    left,
                    top,
                    right,
                    bottom,
                };
                let _ = unsafe { InvalidateRect(Some(hwnd), Some(&part), false) };
            }
        }
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            if message.message == WM_QUIT {
                return Ok(());
            }
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

fn main() -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("PartonControlsExample"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let scale = GetDpiForSystem() as f32 / 96.0;
        let hwnd = CreateWindowExW(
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
        )?;
        APP.set(Some(App::new(hwnd)?));
        follow_theme(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOWDEFAULT);
        run(hwnd)
    }
}
