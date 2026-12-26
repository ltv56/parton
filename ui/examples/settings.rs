//! The settings of an app that makes backups, made with nothing but `parton-ui`. It makes no backups.
//!
//! Run it with `cargo run -p parton-ui --example settings -- settings.txt`. Each change is in that file at once,
//! so there is nothing to confirm. Without a file it forgets them.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::{fs, io};

use parton_ui::{
    Button, Checkbox, Event, Field, Group, Host, Icon, Label, Menu, Picker, Slider, Switch, Theme,
    Ui,
};
use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, IDC_ARROW, IDYES, LoadCursorW, MB_DEFBUTTON2,
    MB_ICONWARNING, MB_YESNO, MessageBoxW, PostQuitMessage, RegisterClassW, SW_SHOWDEFAULT,
    ShowWindow, WINDOW_EX_STYLE, WM_DESTROY, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{Error, Result, w};

const OFTEN: [&str; 4] = ["Every hour", "Every day", "Every week", "Never"];

#[derive(Clone, Copy, PartialEq)]
enum Id {
    Pages,
    Page(Page),
    Name,
    Folder,
    Often,
    Keep,
    OnPower,
    Tell,
    Look(Look),
    Reset,
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Backups,
    App,
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    System,
    Light,
    Dark,
}

#[derive(Clone, PartialEq)]
struct Settings {
    name: String,
    folder: String,
    /// A place in `OFTEN`.
    often: usize,
    /// In days.
    keep: f64,
    on_power: bool,
    tell: bool,
    look: Look,
}

struct App {
    hwnd: HWND,
    host: Rc<Host<Id>>,
    file: Option<PathBuf>,
    settings: Settings,
    page: Page,
}

thread_local! {
    /// For the window procedure.
    static HOST: RefCell<Option<Rc<Host<Id>>>> = const { RefCell::new(None) };
}

impl Page {
    const ALL: [Self; 2] = [Self::Backups, Self::App];

    fn name(self) -> &'static str {
        match self {
            Self::Backups => "Backups",
            Self::App => "This app",
        }
    }
}

impl Look {
    const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    fn name(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    fn theme(self) -> Theme {
        match self {
            Self::System => Theme::system(),
            Self::Light => Theme::light(),
            Self::Dark => Theme::dark(),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            name: "My PC".into(),
            folder: String::new(),
            often: 1,
            keep: 30.0,
            on_power: true,
            tell: false,
            look: Look::System,
        }
    }
}

impl Settings {
    /// What is missing or makes no sense stays as it is in a new app. A file that is there but can't be read is an
    /// error, or the next change would write over it.
    fn load(file: &Path) -> io::Result<Self> {
        let mut all = Self::default();
        let text = match fs::read_to_string(file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            text => text?,
        };
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match key {
                "name" => all.name = value.into(),
                "folder" => all.folder = value.into(),
                "often" => {
                    let often = OFTEN.iter().position(|often| *often == value);
                    all.often = often.unwrap_or(all.often);
                }
                "keep" => {
                    let keep = value
                        .parse()
                        .ok()
                        .filter(|days| (1.0..=90.0).contains(days));
                    all.keep = keep.unwrap_or(all.keep);
                }
                "on_power" => all.on_power = value.parse().unwrap_or(all.on_power),
                "tell" => all.tell = value.parse().unwrap_or(all.tell),
                "look" => {
                    let look = Look::ALL.into_iter().find(|look| look.name() == value);
                    all.look = look.unwrap_or(all.look);
                }
                _ => {}
            }
        }
        Ok(all)
    }

    fn save(&self, file: &Path) -> io::Result<()> {
        let Self {
            name,
            folder,
            keep,
            on_power,
            tell,
            ..
        } = self;
        let (often, look) = (OFTEN[self.often], self.look.name());
        let text = format!(
            "name={name}\nfolder={folder}\noften={often}\nkeep={keep}\non_power={on_power}\ntell={tell}\nlook={look}\n"
        );
        // so that a crash can't leave half a file
        let new = file.with_extension("new");
        fs::write(&new, text)?;
        fs::rename(new, file)
    }
}

impl App {
    fn new(hwnd: HWND, file: Option<PathBuf>) -> Result<Self> {
        let settings = file
            .as_deref()
            .map(Settings::load)
            .transpose()
            .map_err(|e| Error::new(E_FAIL, format!("could not read the file: {e}")))?;
        let host = Rc::new(Host::new(hwnd.0)?);
        HOST.set(Some(host.clone()));
        let app = Self {
            hwnd,
            host,
            settings: settings.unwrap_or_default(),
            file,
            page: Page::Backups,
        };
        app.follow();
        Ok(app)
    }

    /// Brings what the host keeps itself in line with the settings.
    fn follow(&self) {
        let look = self.settings.look;
        self.host.set_theme(move || look.theme());
        self.host.show(|ui| self.content(ui));
        self.host.set_text(&Id::Name, &self.settings.name);
    }

    /// The pages at the left, and the chosen one.
    fn content(&self, ui: &Ui<Id>) -> Group<Id> {
        let pages = ui.list(Id::Pages, Page::ALL.len(), 36.0, |at| {
            let name = Label::new(Page::ALL[at].name()).one_line();
            Group::row().padding(12.0).padding_y(0.0).with(name)
        });
        let chosen = Page::ALL.iter().position(|page| *page == self.page);
        let side = Group::column()
            .width(180.0)
            .padding(12.0)
            .with(pages.chosen("Pages", chosen));
        let page = Group::column()
            .fill()
            .padding(20.0)
            .gap(12.0)
            .with(Label::new(self.page.name()).title());
        let page = match self.page {
            Page::Backups => page.with(self.backups()),
            Page::App => page.with(self.app()).with(self.reset()),
        };
        Group::row()
            .gap(0.0)
            .with(side)
            .with(page.scroll(Id::Page(self.page)))
    }

    fn backups(&self) -> Group<Id> {
        let all = &self.settings;
        let folder = match &*all.folder {
            "" => "No folder yet",
            folder => folder,
        };
        let folder = Group::row()
            .gap(16.0)
            .with(about("Folder", folder))
            .with(Button::new(Id::Folder, "Choose…").icon(Icon::new('\u{E8B7}')));
        let often = Menu::new(Id::Often, "How often", Some(all.often));
        let often = OFTEN.into_iter().fold(often, Menu::choice);
        let days = match all.keep {
            1.0 => "1 day".to_string(),
            days => format!("{days} days"),
        };
        let keep = Slider::new(Id::Keep, "Keep each one for", all.keep)
            .range(1.0, 90.0)
            .step(1.0)
            .text(&*days);
        let keep = Group::column()
            .gap(0.0)
            .with(row("Keep each one for").with(Label::new(days).quiet()))
            .with(keep);
        Group::column()
            .card()
            .gap(14.0)
            .with(row("Name of this PC").with(Field::new(Id::Name, "Name of this PC")))
            .with(folder)
            .with(row("How often").with(often))
            .with(keep)
            .with(Checkbox::new(
                Id::OnPower,
                "Only while the PC is plugged in",
                all.on_power,
            ))
    }

    fn app(&self) -> Group<Id> {
        let all = &self.settings;
        let look = Picker::new("Look", Id::Look(all.look));
        let look = Look::ALL.into_iter().fold(look, |picker, look| {
            picker.choice(Id::Look(look), look.name())
        });
        let tell = Group::row()
            .gap(16.0)
            .with(about("Tell me", "When a backup is done, or did not work"))
            .with(Switch::new(Id::Tell, "Tell me", all.tell));
        Group::column()
            .card()
            .gap(14.0)
            .with(row("Look").with(look))
            .with(tell)
    }

    fn reset(&self) -> Group<Id> {
        let changed = self.settings != Settings::default();
        Group::row()
            .card()
            .gap(16.0)
            .with(about("Reset", "Your backups stay where they are"))
            .with(Button::new(Id::Reset, "Reset…").enabled(changed))
    }

    fn handle(&mut self, event: Event<Id>) {
        let all = &mut self.settings;
        match event {
            Event::Clicked(Id::OnPower) => all.on_power = !all.on_power,
            Event::Clicked(Id::Tell) => all.tell = !all.tell,
            Event::Clicked(Id::Look(look)) => {
                all.look = look;
                self.host.set_theme(move || look.theme());
            }
            Event::Clicked(Id::Folder) => {
                // the user can also close the dialog, which is an error too
                if let Ok(folder) = choose_folder(self.hwnd) {
                    all.folder = folder;
                }
            }
            Event::Clicked(Id::Reset) if wants_reset(self.hwnd) => {
                *all = Settings::default();
                self.follow();
            }
            Event::Row(Id::Pages, at) => {
                self.page = Page::ALL[at];
                self.follow();
            }
            Event::Row(Id::Often, often) => all.often = often,
            Event::Value(Id::Keep, days) => all.keep = days,
            Event::Typed(Id::Name) => all.name = self.host.text(&Id::Name),
            _ => {}
        }
    }
}

/// What it is, and at the right edge what comes next.
fn row(text: &str) -> Group<Id> {
    Group::row().gap(16.0).with(Label::new(text).fill())
}

fn about(what: &str, more: &str) -> Group<Id> {
    Group::column()
        .gap(0.0)
        .fill()
        .with(Label::new(what))
        .with(Label::new(more).small().quiet())
}

fn wants_reset(window: HWND) -> bool {
    let text = w!("Put all settings back to what they were in the beginning?");
    let kind = MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2;
    unsafe { MessageBoxW(Some(window), text, w!("Reset"), kind) == IDYES }
}

fn choose_folder(window: HWND) -> Result<String> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        dialog.Show(Some(window))?;
        let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let folder = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(folder?)
    }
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
    // for the dialog that chooses a folder
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let hwnd = window()?;
    let mut app = App::new(hwnd, std::env::args_os().nth(1).map(PathBuf::from))?;
    let _ = unsafe { ShowWindow(hwnd, SW_SHOWDEFAULT) };
    let mut saved = app.settings.clone();
    loop {
        let event = match app.host.next_event() {
            Ok(Some(event)) => event,
            Ok(None) => return Ok(()),
            // the last change is worth more than one frame
            Err(e) => {
                eprintln!("could not draw: {e}");
                continue;
            }
        };
        app.handle(event);
        app.host.show(|ui| app.content(ui));
        if app.settings != saved {
            saved = app.settings.clone();
            if let Some(Err(e)) = app.file.as_deref().map(|file| saved.save(file)) {
                eprintln!("could not save: {e}");
            }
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
            lpszClassName: w!("PartonSettingsExample"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let scale = GetDpiForSystem() as f32 / 96.0;
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            w!("Settings"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            (660.0 * scale) as i32,
            (520.0 * scale) as i32,
            None,
            None,
            Some(instance),
            None,
        )
    }
}
