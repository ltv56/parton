//! A list of things to do, made with nothing but `parton-ui`.
//!
//! Run it with `cargo run -p parton-ui --example tasks -- tasks.txt`. It keeps the tasks in that file, or
//! nowhere without one.
//!
//! Ctrl+N goes to a new task, Ctrl+F finds, Enter or F2 changes the text of a task, Delete removes it and
//! Ctrl+Z brings it back.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::{fs, io};

use parton_ui::{Button, Checkbox, Event, Field, Group, Host, Icon, Label, Picker, Ui};
use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_DELETE, VK_F, VK_F2, VK_N, VK_Z,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, IDC_ARROW, LoadCursorW, PostQuitMessage,
    RegisterClassW, SW_SHOWDEFAULT, ShowWindow, WINDOW_EX_STYLE, WM_DESTROY, WNDCLASSW,
    WS_OVERLAPPEDWINDOW,
};
use windows::core::{Error, Result, w};

#[derive(Clone, Copy, PartialEq)]
enum Id {
    New,
    Add,
    Find,
    List,
    /// The box in front of a task.
    Done(usize),
    Text,
    When(When),
    Delete,
    Undo,
}

#[derive(Clone, Copy, PartialEq)]
enum When {
    Today,
    Week,
    Later,
}

#[derive(Clone)]
struct Task {
    text: String,
    when: When,
    done: bool,
}

struct App {
    host: Rc<Host<Id>>,
    file: Option<PathBuf>,
    tasks: Vec<Task>,
    /// Those that have the text that the user looks for.
    found: Vec<usize>,
    chosen: Option<usize>,
    /// The last one, and where it was.
    deleted: Option<(usize, Task)>,
}

thread_local! {
    /// For the window procedure.
    static HOST: RefCell<Option<Rc<Host<Id>>>> = const { RefCell::new(None) };
}

impl When {
    const ALL: [Self; 3] = [Self::Today, Self::Week, Self::Later];

    fn name(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Week => "This week",
            Self::Later => "Later",
        }
    }
}

impl Task {
    /// One line in the file: is it done, a place in `When::ALL`, and the text.
    fn line(&self) -> String {
        let done = if self.done { 'x' } else { '-' };
        let when = When::ALL.iter().position(|when| *when == self.when);
        format!("{done} {} {}", when.unwrap_or_default(), self.text)
    }

    fn from_line(line: &str) -> Option<Self> {
        let mut parts = line.splitn(3, ' ');
        let done = parts.next()? == "x";
        let when = When::ALL.get(parts.next()?.parse::<usize>().ok()?)?;
        Some(Self {
            text: parts.next()?.to_string(),
            when: *when,
            done,
        })
    }
}

impl App {
    fn new(hwnd: HWND, file: Option<PathBuf>) -> Result<Self> {
        let tasks = file
            .as_deref()
            .map(load)
            .transpose()
            .map_err(|e| Error::new(E_FAIL, format!("could not read the file: {e}")))?
            .unwrap_or_default();
        let host = Rc::new(Host::new(hwnd.0)?);
        HOST.set(Some(host.clone()));
        let mut app = Self {
            host,
            tasks,
            file,
            found: Vec::new(),
            chosen: None,
            deleted: None,
        };
        app.find();
        Ok(app)
    }

    fn show(&self) {
        self.host.show(|ui| self.content(ui));
    }

    fn content(&self, ui: &Ui<Id>) -> Group<Id> {
        let left = self.tasks.iter().filter(|task| !task.done).count();
        let head = Group::row()
            .with(Label::new("Tasks").title().fill())
            .with(Label::new(format!("{left} to do")).quiet());
        let add = Group::row()
            .gap(10.0)
            .with(Field::new(Id::New, "New task").hint("New task"))
            .with(Button::new(Id::Add, "Add").icon(Icon::ADD).main());
        let list = ui.list(Id::List, self.found.len(), 42.0, |row| {
            let at = self.found[row];
            let task = &self.tasks[at];
            let done = Checkbox::new(Id::Done(at), &*task.text, task.done);
            Group::row()
                .padding(10.0)
                .padding_y(0.0)
                .with(Group::row().fill().with(done))
                .with(Label::new(task.when.name()).small().quiet())
        });
        let row = self
            .chosen
            .and_then(|chosen| self.found.iter().position(|at| *at == chosen));
        let mut list = Group::column()
            .card()
            .padding(6.0)
            .with(list.chosen("Tasks", row));
        if self.found.is_empty() {
            let nothing = match self.tasks.is_empty() {
                true => "Nothing to do. Write a task above and press Enter.",
                false => "No task has this text.",
            };
            let nothing = Group::column().with(Label::new(nothing).quiet());
            list = Group::column().card().with(nothing);
        }
        let mut window = Group::column()
            .padding(20.0)
            .gap(12.0)
            .with(head)
            .with(add)
            .with(Field::new(Id::Find, "Find").hint("Find").search())
            .with(list);
        if let Some(task) = self.chosen.map(|at| &self.tasks[at]) {
            window = window.with(change(task));
        }
        if let Some((_, task)) = &self.deleted {
            let gone = Label::new(format!("Deleted “{}”", task.text));
            let undo = Button::new(Id::Undo, "Undo");
            window = window.with(Group::row().gap(16.0).with(gone.quiet().fill()).with(undo));
        }
        window
    }

    fn handle(&mut self, event: Event<Id>) {
        match event {
            Event::Clicked(Id::Add) | Event::Entered(Id::New) => self.add(),
            Event::Clicked(Id::Done(at)) => self.tasks[at].done = !self.tasks[at].done,
            Event::Clicked(Id::When(when)) => {
                if let Some(at) = self.chosen {
                    self.tasks[at].when = when;
                }
            }
            // Enter or the space bar in the list
            Event::Clicked(Id::List) | Event::Key(F2) => self.host.focus(&Id::Text),
            Event::Clicked(Id::Delete) | Event::Key(DELETE) => self.delete(),
            Event::Clicked(Id::Undo) => self.undo(),
            Event::Row(_, row) => self.choose(self.found.get(row).copied()),
            Event::Typed(Id::Find) => self.find(),
            Event::Typed(Id::Text) => {
                if let Some(at) = self.chosen {
                    self.tasks[at].text = self.host.text(&Id::Text);
                }
            }
            Event::Entered(Id::Find | Id::Text) => self.host.focus(&Id::List),
            Event::Key(key) if unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0 => {
                match VIRTUAL_KEY(key) {
                    VK_N => self.host.focus(&Id::New),
                    VK_F => self.host.focus(&Id::Find),
                    VK_Z => self.undo(),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn choose(&mut self, task: Option<usize>) {
        self.chosen = task;
        let text = task.map_or("", |at| &self.tasks[at].text);
        self.host.set_text(&Id::Text, text);
    }

    fn find(&mut self) {
        let wanted = self.host.text(&Id::Find).to_lowercase();
        let found = |(at, task): (usize, &Task)| {
            let text = task.text.to_lowercase();
            text.contains(wanted.trim()).then_some(at)
        };
        self.found = self.tasks.iter().enumerate().filter_map(found).collect();
        let chosen = self.chosen.filter(|at| self.found.contains(at));
        self.choose(chosen);
    }

    fn add(&mut self) {
        let text = self.host.text(&Id::New).trim().to_string();
        if text.is_empty() {
            return;
        }
        self.host.set_text(&Id::New, "");
        // or the new one might not be among those that were found
        self.host.set_text(&Id::Find, "");
        self.insert(
            0,
            Task {
                text,
                when: When::Today,
                done: false,
            },
        );
    }

    fn insert(&mut self, at: usize, task: Task) {
        self.tasks.insert(at, task);
        self.chosen = Some(at);
        self.find();
    }

    fn delete(&mut self) {
        let Some(at) = self.chosen else { return };
        let row = self.found.iter().position(|found| *found == at);
        self.deleted = Some((at, self.tasks.remove(at)));
        self.chosen = None;
        self.find();
        // the next one, so that Delete can be pressed again
        let last = self.found.len().checked_sub(1);
        let next = row.zip(last).map(|(row, last)| self.found[row.min(last)]);
        self.choose(next);
    }

    fn undo(&mut self) {
        if let Some((at, task)) = self.deleted.take() {
            self.host.set_text(&Id::Find, "");
            self.insert(at, task);
        }
    }

    fn save(&self) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let lines: Vec<_> = self.tasks.iter().map(Task::line).collect();
        // never half a file
        let new = file.with_extension("new");
        fs::write(&new, lines.join("\n"))?;
        fs::rename(new, file)
    }
}

const F2: u16 = VK_F2.0;
const DELETE: u16 = VK_DELETE.0;

/// What can be changed about the chosen task.
fn change(task: &Task) -> Group<Id> {
    let when = Picker::new("When", Id::When(task.when));
    let when = When::ALL.into_iter().fold(when, |picker, when| {
        picker.choice(Id::When(when), when.name())
    });
    let below = Group::row()
        .with(Group::row().fill().with(when))
        .with(Button::only_icon(Id::Delete, Icon::DELETE, "Delete"));
    Group::column()
        .card()
        .gap(12.0)
        .with(Field::new(Id::Text, "Text of the task"))
        .with(below)
}

/// A line that makes no sense is left out. A file that is there but can't be read is an error, or the next change would
/// write over it.
fn load(file: &Path) -> io::Result<Vec<Task>> {
    let text = match fs::read_to_string(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        text => text?,
    };
    Ok(text.lines().filter_map(Task::from_line).collect())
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
    let mut app = App::new(hwnd, std::env::args_os().nth(1).map(PathBuf::from))?;
    app.show();
    app.host.focus(&Id::New);
    let _ = unsafe { ShowWindow(hwnd, SW_SHOWDEFAULT) };
    loop {
        let event = match app.host.next_event() {
            Ok(Some(event)) => event,
            Ok(None) => return Ok(()),
            // what the user wrote is worth more than one frame
            Err(e) => {
                eprintln!("could not draw: {e}");
                continue;
            }
        };
        let changed = event != Event::Show;
        app.handle(event);
        app.show();
        if changed && let Err(e) = app.save() {
            eprintln!("could not save: {e}");
        }
    }
}

fn window() -> Result<HWND> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("PartonTasksExample"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let scale = GetDpiForSystem() as f32 / 96.0;
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            w!("Tasks"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            (460.0 * scale) as i32,
            (640.0 * scale) as i32,
            None,
            None,
            Some(instance),
            None,
        )
    }
}
