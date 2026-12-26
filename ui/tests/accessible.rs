//! Looks at a window the way a screen reader does, with UI Automation, from another thread.

use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use parton_ui::{
    Accessibility, Button, Checkbox, Field, Fields, Group, Icon, Image, Label, Menu, Picker,
    Picture, Progress, Slider, Switch, Theme, Ui,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, ExpandCollapseState_Collapsed, ExpandCollapseState_Expanded, IUIAutomation,
    IUIAutomationElement, IUIAutomationElement4, IUIAutomationElement6,
    IUIAutomationExpandCollapsePattern, IUIAutomationInvokePattern, IUIAutomationRangeValuePattern,
    IUIAutomationScrollItemPattern, IUIAutomationSelectionItemPattern, IUIAutomationTogglePattern,
    IUIAutomationValuePattern, ToggleState_Off, ToggleState_On, TreeScope_Children,
    TreeScope_Descendants, UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId,
    UIA_ComboBoxControlTypeId, UIA_EditControlTypeId, UIA_ExpandCollapsePatternId,
    UIA_ImageControlTypeId, UIA_InvokePatternId, UIA_ListControlTypeId, UIA_ListItemControlTypeId,
    UIA_ProgressBarControlTypeId, UIA_RadioButtonControlTypeId, UIA_RangeValuePatternId,
    UIA_ScrollItemPatternId, UIA_SelectionItemPatternId, UIA_SliderControlTypeId,
    UIA_TextControlTypeId, UIA_TogglePatternId, UIA_ValuePatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, PostMessageW,
    PostQuitMessage, RegisterClassW, SW_SHOW, SendMessageW, ShowWindow, WINDOW_EX_STYLE, WM_APP,
    WM_CLOSE, WM_DESTROY, WM_GETOBJECT, WNDCLASSW, WS_POPUP,
};
use windows::core::{Interface, w};

#[path = "desktop/mod.rs"]
mod desktop;
use desktop::own_desktop;

const ASKED: u32 = WM_APP;
const RENAME: u32 = WM_APP + 1;
const TAB: u32 = WM_APP + 2;
const PICK: u32 = WM_APP + 3;
const SLIDE: u32 = WM_APP + 4;
const WRITE: u32 = WM_APP + 5;
const HIDE: u32 = WM_APP + 6;
const LIST: u32 = WM_APP + 7;
const CHOOSE: u32 = WM_APP + 8;
const TWINS: u32 = WM_APP + 9;
const TWO_LISTS: u32 = WM_APP + 11;
const HIGH: u32 = WM_APP + 10;
const LANGUAGE: u32 = WM_APP + 12;
const ICON: u32 = WM_APP + 13;
const PICTURES: u32 = WM_APP + 14;

struct App {
    ui: Ui<&'static str>,
    accessibility: Accessibility,
    fields: Fields<&'static str>,
    clicked: Sender<&'static str>,
    /// The chosen one.
    task: Option<usize>,
    /// It only goes forward, a second with each message.
    now: Instant,
}

impl App {
    fn menu(&mut self, chosen: usize) {
        let menu = Menu::new("language", "Language", Some(chosen));
        let menu = menu.choice("English").choice("Tiếng Việt").choice("中文");
        self.ui.show(menu, self.now);
    }

    /// A long list, of which two rows can be seen.
    fn tasks(&mut self, chosen: Option<usize>) {
        self.task = chosen;
        let row = |at: usize| {
            Group::row()
                // every row needs an id of its own
                .with(Checkbox::new(
                    format!("{at}").leak() as &str,
                    format!("Task {at}"),
                    false,
                ))
                .with(Label::new("Today"))
        };
        let list = self.ui.list("tasks", 1000, 50.0, row);
        self.ui.show(list.chosen("Tasks", chosen), self.now);
    }
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with_app<R>(change: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with_borrow_mut(|app| app.as_mut().map(change))
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_GETOBJECT => {
            let answer = with_app(|app| app.accessibility.answer(&app.ui, wparam.0, lparam.0));
            if let Some(answer) = answer.flatten() {
                return LRESULT(answer.send());
            }
        }
        ASKED => {
            with_app(|app| {
                if let Some(id) = app.ui.asked(wparam.0, lparam.0, app.now) {
                    app.clicked.send(id).unwrap();
                }
            });
        }
        RENAME => {
            with_app(|app| {
                let saved = Group::row()
                    .with(Label::new("All is safe"))
                    .with(Button::new("save", "Saved"))
                    .with(Switch::new("backup", "Backup", true))
                    .with(Checkbox::new("sound", "Sound", false));
                app.ui.show(saved, app.now);
            });
        }
        PICK => {
            with_app(|app| {
                let picker = Picker::new("Size", "large")
                    .choice("small", "Small")
                    .choice("large", "Large");
                let row = Group::row()
                    .with(Button::new("save", "Save").tip("Ctrl+S"))
                    .with(picker)
                    .with(Button::new("cancel", "Cancel").enabled(false));
                app.ui.show(row, app.now);
            });
        }
        SLIDE => {
            with_app(|app| {
                let value = match app.ui.new_value() {
                    Some((_, value)) => value,
                    None if app.ui.area(&"size").is_some() => return,
                    None => 20.0,
                };
                let slider = Slider::new("size", "Size", value)
                    .text("twenty")
                    .range(10.0, 60.0)
                    .step(5.0);
                let column = Group::column()
                    .with(slider)
                    .with(Progress::new("Download", 0.25))
                    .with(Progress::endless("Search"));
                app.ui.show(column, app.now);
            });
        }
        WRITE => {
            // Windows does not tell about a window in one that is hidden.
            let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
            with_app(|app| {
                let row = Group::row()
                    .with(Button::new("save", "Save"))
                    .with(Field::new("name", "Your name"))
                    .with(Button::new("cancel", "Cancel"));
                app.ui.show(row, app.now);
                app.fields.set_text(&"name", "Ann");
            });
        }
        HIDE => {
            let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
            with_app(|app| {
                app.ui
                    .show(Field::new("word", "Password").password(), app.now);
                app.fields.set_text(&"word", "secret");
            });
        }
        LIST => {
            with_app(|app| {
                let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
                let list = names.into_iter().fold(Group::column(), |list, name| {
                    list.with(Button::new(name, name))
                });
                let row = Group::row().with(list.scroll("list"));
                app.ui.set_size((300.0, 100.0), app.now);
                app.ui.show(row.with(Button::new("save", "Save")), app.now);
            });
        }
        TWINS => {
            with_app(|app| {
                let row = Group::row()
                    .with(Button::new("save", "One"))
                    .with(Button::new("save", "Two"));
                app.ui.show(row, app.now);
            });
        }
        ICON => {
            let button = Button::only_icon("delete", Icon::DELETE, "Delete");
            with_app(|app| app.ui.show(button, app.now));
        }
        PICTURES => {
            let image = Image::from_rgba(1, 1, &[255; 4]);
            let face = Picture::new(&image, 20.0, 20.0).name("Ánh");
            let decoration = Picture::new(&image, 20.0, 20.0);
            let both = Group::row().with(decoration).with(face);
            with_app(|app| app.ui.show(both, app.now));
        }
        LANGUAGE => {
            with_app(|app| app.menu(0));
        }
        HIGH => {
            with_app(|app| {
                app.ui.set_size((300.0, 100.0), app.now);
                let row = |at: usize| {
                    let button = |part: &str| {
                        let text = format!("{part} {at}");
                        Button::new(text.clone().leak() as &str, text)
                    };
                    Group::column().with(button("Upper")).with(button("Lower"))
                };
                let list = app.ui.list("high", 3, 30.0, row);
                app.ui.show(list.chosen("High", Some(0)), app.now);
            });
        }
        TWO_LISTS => {
            with_app(|app| {
                app.ui.set_size((300.0, 100.0), app.now);
                let list = |app: &App| {
                    let row = |at: usize| Label::new(format!("Row {at}"));
                    let list = app.ui.list("twin", 20, 40.0, row);
                    list.chosen("Twin", None)
                };
                let row = Group::row().with(list(app)).with(list(app));
                app.ui.show(row, app.now);
            });
        }
        CHOOSE => {
            with_app(|app| {
                app.ui.set_size((300.0, 100.0), app.now);
                app.tasks(Some(1));
            });
        }
        TAB => {
            let _ = unsafe { SetFocus(Some(hwnd)) };
            with_app(|app| app.ui.focus_next(false));
        }
        WM_DESTROY => {
            APP.take();
            unsafe { PostQuitMessage(0) };
        }
        _ => {}
    }
    // long after all that glides stands still
    for _ in 0..2 {
        with_app(|app| {
            match app.ui.new_row() {
                Some(("language", row)) => app.menu(row),
                Some((_, row)) => app.tasks(Some(row)),
                None => {}
            }
            app.ui.tick(app.now);
            if app.ui.wants_rows() {
                app.tasks(app.task);
            }
            app.now += Duration::from_secs(1);
        });
    }
    if let Some(changes) = with_app(|app| app.fields.update(&mut app.ui)).flatten() {
        changes.apply();
    }
    if let Some(events) = with_app(|app| app.accessibility.update(&app.ui)).flatten() {
        events.raise();
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// A window that nobody sees, with two buttons.
struct Window {
    hwnd: isize,
    clicked: Receiver<&'static str>,
    thread: Option<JoinHandle<()>>,
}

impl Window {
    fn new() -> Self {
        let (tell, hwnd) = channel();
        let (click, clicked) = channel();
        own_desktop();
        let thread = std::thread::spawn(move || unsafe {
            own_desktop();
            let class = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                lpszClassName: w!("PartonAccessibleTest"),
                ..Default::default()
            };
            // the second test finds it registered
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class.lpszClassName,
                w!("Test"),
                WS_POPUP,
                100,
                200,
                300,
                100,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let mut ui = Ui::new(Theme::dark());
            let buttons = Group::row()
                .padding(20.0)
                .with(Button::new("save", "Save").main())
                .with(Button::new("cancel", "Cancel"));
            ui.show(buttons, Instant::now());
            APP.set(Some(App {
                ui,
                accessibility: Accessibility::new(hwnd.0, ASKED),
                fields: Fields::new(hwnd.0),
                clicked: click,
                task: None,
                now: Instant::now(),
            }));
            tell.send(hwnd.0 as isize).unwrap();
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                DispatchMessageW(&message);
            }
        });
        Self {
            hwnd: hwnd.recv().unwrap(),
            clicked,
            thread: Some(thread),
        }
    }

    fn hwnd(&self) -> HWND {
        HWND(self.hwnd as _)
    }

    fn post(&self, msg: u32) {
        unsafe { PostMessageW(Some(self.hwnd()), msg, WPARAM(0), LPARAM(0)) }.unwrap();
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.post(WM_CLOSE);
        let ended = self.thread.take().unwrap().join();
        assert!(ended.is_ok() || std::thread::panicking());
    }
}

fn automation() -> IUIAutomation {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap()
    }
}

fn name(element: &IUIAutomationElement) -> String {
    // it may have gone away just now
    let name = unsafe { element.CurrentName() }.unwrap_or_default();
    String::from_utf16_lossy(&name)
}

/// The names of the controls in the window, and the controls.
fn controls(client: &IUIAutomation, window: &Window) -> Vec<(String, IUIAutomationElement)> {
    let root = unsafe { client.ElementFromHandle(window.hwnd()) };
    inside(client, &root.unwrap())
}

fn inside(
    client: &IUIAutomation,
    root: &IUIAutomationElement,
) -> Vec<(String, IUIAutomationElement)> {
    unsafe {
        let all = client.CreateTrueCondition().unwrap();
        let found = root.FindAll(TreeScope_Children, &all).unwrap();
        (0..found.Length().unwrap())
            .map(|at| found.GetElement(at).unwrap())
            .map(|element| (name(&element), element))
            .collect()
    }
}

/// UI Automation hears of a change a bit later.
fn soon(mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

#[test]
fn a_screen_reader_finds_the_buttons_and_clicks_one() {
    let (window, client) = (Window::new(), automation());
    let found = controls(&client, &window);
    let names: Vec<_> = found.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Save", "Cancel"]);
    let cancel = &found[1].1;
    unsafe {
        assert_eq!(cancel.CurrentControlType(), Ok(UIA_ButtonControlTypeId));
        assert!(cancel.CurrentIsKeyboardFocusable().unwrap().as_bool());
        let invoke: IUIAutomationInvokePattern =
            cancel.GetCurrentPatternAs(UIA_InvokePatternId).unwrap();
        invoke.Invoke().unwrap();
    }
    let clicked = window.clicked.recv_timeout(Duration::from_secs(5));
    assert_eq!(clicked, Ok("cancel"));
    // Any program can send the message, also for a button that is not there.
    window.post(ASKED);
    assert_eq!(controls(&client, &window).len(), 2);
    assert!(window.clicked.try_recv().is_err());
}

#[test]
fn a_screen_reader_hears_of_a_new_text_and_a_button_that_went_away() {
    let (window, client) = (Window::new(), automation());
    let save = controls(&client, &window).remove(0).1;
    window.post(RENAME);
    assert!(soon(|| name(&save) == "Saved"));
    let found = controls(&client, &window);
    let names: Vec<_> = found.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["All is safe", "Saved", "Backup", "Sound"]);
    let label = &found[0].1;
    unsafe {
        assert_eq!(label.CurrentControlType(), Ok(UIA_TextControlTypeId));
        assert!(!label.CurrentIsKeyboardFocusable().unwrap().as_bool());
        let backup = &found[2].1;
        let toggle: IUIAutomationTogglePattern =
            backup.GetCurrentPatternAs(UIA_TogglePatternId).unwrap();
        assert_eq!(toggle.CurrentToggleState(), Ok(ToggleState_On));
        toggle.Toggle().unwrap();
        let sound = &found[3].1;
        assert_eq!(sound.CurrentControlType(), Ok(UIA_CheckBoxControlTypeId));
        let toggle: IUIAutomationTogglePattern =
            sound.GetCurrentPatternAs(UIA_TogglePatternId).unwrap();
        assert_eq!(toggle.CurrentToggleState(), Ok(ToggleState_Off));
    }
    let clicked = window.clicked.recv_timeout(Duration::from_secs(5));
    assert_eq!(clicked, Ok("backup"));
}

#[test]
fn a_screen_reader_finds_the_choices_in_their_picker() {
    let (window, client) = (Window::new(), automation());
    window.post(PICK);
    let names = |found: &[(String, IUIAutomationElement)]| {
        let names: Vec<_> = found.iter().map(|(name, _)| name.as_str()).collect();
        names.join(" ")
    };
    assert!(soon(
        || names(&controls(&client, &window)) == "Save Size Cancel"
    ));
    let all = controls(&client, &window);
    let enabled = |at: usize| unsafe { all[at].1.CurrentIsEnabled().unwrap().as_bool() };
    assert_eq!([0, 1, 2].map(enabled), [true, true, false]);
    let save: IUIAutomationElement6 = all[0].1.cast().unwrap();
    let tip = unsafe { save.CurrentFullDescription() };
    assert_eq!(tip.unwrap(), "Ctrl+S");
    let picker = all[1].1.clone();
    let choices = inside(&client, &picker);
    assert_eq!(names(&choices), "Small Large");
    let item = |at: usize| -> IUIAutomationSelectionItemPattern {
        let choice = &choices[at].1;
        unsafe {
            assert_eq!(
                choice.CurrentControlType(),
                Ok(UIA_RadioButtonControlTypeId)
            );
            choice
                .GetCurrentPatternAs(UIA_SelectionItemPatternId)
                .unwrap()
        }
    };
    let (small, large) = (item(0), item(1));
    unsafe {
        assert!(!small.CurrentIsSelected().unwrap().as_bool());
        assert!(large.CurrentIsSelected().unwrap().as_bool());
        small.Select().unwrap();
    }
    let clicked = window.clicked.recv_timeout(Duration::from_secs(5));
    assert_eq!(clicked, Ok("small"));
}

#[test]
fn a_screen_reader_moves_a_slider_and_reads_a_progress() {
    let (window, client) = (Window::new(), automation());
    window.post(SLIDE);
    assert!(soon(|| controls(&client, &window)[0].0 == "Size"));
    let slider = controls(&client, &window).remove(0).1;
    let range: IUIAutomationRangeValuePattern = unsafe {
        assert_eq!(slider.CurrentControlType(), Ok(UIA_SliderControlTypeId));
        slider.GetCurrentPatternAs(UIA_RangeValuePatternId).unwrap()
    };
    unsafe {
        assert_eq!(range.CurrentMinimum(), Ok(10.0));
        assert_eq!(range.CurrentMaximum(), Ok(60.0));
        assert_eq!(range.CurrentSmallChange(), Ok(5.0));
        assert_eq!(range.CurrentValue(), Ok(20.0));
        let text: IUIAutomationValuePattern =
            slider.GetCurrentPatternAs(UIA_ValuePatternId).unwrap();
        assert_eq!(text.CurrentValue().unwrap(), "twenty");
        assert!(!range.CurrentIsReadOnly().unwrap().as_bool());
        range.SetValue(43.0).unwrap();
        let progress = controls(&client, &window).remove(1).1;
        assert_eq!(name(&progress), "Download");
        assert_eq!(
            progress.CurrentControlType(),
            Ok(UIA_ProgressBarControlTypeId)
        );
        let done: IUIAutomationRangeValuePattern = progress
            .GetCurrentPatternAs(UIA_RangeValuePatternId)
            .unwrap();
        assert_eq!(done.CurrentValue(), Ok(25.0));
        assert!(done.CurrentIsReadOnly().unwrap().as_bool());
        // nobody knows how much of it is done
        let endless = controls(&client, &window).remove(2).1;
        assert_eq!(name(&endless), "Search");
        assert_eq!(
            endless.CurrentControlType(),
            Ok(UIA_ProgressBarControlTypeId)
        );
        let done =
            endless.GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId);
        assert!(done.is_err());
    }
    assert!(soon(|| {
        window.post(SLIDE);
        unsafe { range.CurrentValue() == Ok(45.0) }
    }));
}

fn field(client: &IUIAutomation, window: &Window) -> IUIAutomationElement {
    let find = || unsafe {
        let root = client.ElementFromHandle(window.hwnd()).unwrap();
        let all = client.CreateTrueCondition().unwrap();
        let found = root.FindAll(TreeScope_Descendants, &all).unwrap();
        (0..found.Length().unwrap())
            .filter_map(|at| found.GetElement(at).ok())
            .find(|element| element.CurrentControlType() == Ok(UIA_EditControlTypeId))
    };
    assert!(soon(|| find().is_some()));
    find().unwrap()
}

#[test]
fn a_screen_reader_reads_and_writes_a_field() {
    let (window, client) = (Window::new(), automation());
    window.post(WRITE);
    let field = field(&client, &window);
    assert_eq!(name(&field), "Your name");
    let text: IUIAutomationValuePattern =
        unsafe { field.GetCurrentPatternAs(UIA_ValuePatternId) }.unwrap();
    assert!(soon(|| unsafe { text.CurrentValue().unwrap() } == "Ann"));
    unsafe { text.SetValue(&"Bình".into()) }.unwrap();
    assert!(soon(|| unsafe { text.CurrentValue().unwrap() } == "Bình"));
    // Next to the others is the window that holds it, without a name, so it is not read twice.
    let all = controls(&client, &window);
    let mut names: Vec<_> = all.iter().map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["", "Cancel", "Save"]);
}

#[test]
fn a_screen_reader_does_not_read_a_password() {
    let (window, client) = (Window::new(), automation());
    window.post(HIDE);
    let field = field(&client, &window);
    assert!(soon(|| name(&field) == "Password"));
    assert!(soon(|| unsafe { field.CurrentIsPassword() }
        .unwrap()
        .as_bool()));
    let text =
        unsafe { field.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) };
    let text = text.and_then(|text| unsafe { text.CurrentValue() });
    assert!(text.is_err() || text.is_ok_and(|text| text.is_empty()));
}

#[test]
fn a_screen_reader_goes_through_what_scrolls() {
    let (window, client) = (Window::new(), automation());
    window.post(LIST);
    let names = |element: &IUIAutomationElement| {
        let all = inside(&client, element).into_iter();
        all.map(|(name, _)| name).collect::<Vec<_>>()
    };
    let list = || {
        controls(&client, &window)
            .into_iter()
            .find(|(name, _)| name.is_empty())
    };
    assert!(soon(|| list().is_some()));
    let (_, list) = list().unwrap();
    // what is seen, and the next one
    assert_eq!(names(&list), ["a", "b", "c", "d"]);
    for next in ["d", "e", "f", "g", "h"] {
        assert!(soon(|| names(&list)
            .last()
            .is_some_and(|last| last == next)));
        let (_, last) = inside(&client, &list).pop().unwrap();
        let show = unsafe { last.GetCurrentPatternAs(UIA_ScrollItemPatternId) };
        let show: IUIAutomationScrollItemPattern = show.unwrap();
        unsafe { show.ScrollIntoView() }.unwrap();
    }
    assert!(soon(|| !names(&list).contains(&"a".into())));
    assert_eq!(names(&list).last().unwrap(), "h");
    // It is still the same one when the app shows it again.
    unsafe { SendMessageW(window.hwnd(), LIST, None, None) };
    assert_eq!(names(&list).last().unwrap(), "h");
    assert!(window.clicked.try_recv().is_err());
}

/// A mistake of the app, but a screen reader should not end it.
#[test]
fn two_that_scroll_with_the_same_id_do_not_crash() {
    let (window, client) = (Window::new(), automation());
    assert_eq!(controls(&client, &window).len(), 2);
    for _ in 0..3 {
        window.post(TWO_LISTS);
        let lists = || {
            let all = controls(&client, &window).into_iter();
            all.filter(|(name, _)| name == "Twin").count()
        };
        assert!(soon(|| lists() == 2));
    }
}

/// The same for buttons.
#[test]
fn two_with_the_same_id_do_not_crash() {
    let (window, client) = (Window::new(), automation());
    let names = || {
        let all = controls(&client, &window).into_iter();
        all.map(|(name, _)| name).collect::<Vec<_>>()
    };
    assert_eq!(names(), ["Save", "Cancel"]);
    for _ in 0..2 {
        window.post(TWINS);
        assert!(soon(|| names() == ["One", "Two"]));
    }
}

#[test]
fn a_screen_reader_goes_through_a_long_list() {
    let (window, client) = (Window::new(), automation());
    window.post(CHOOSE);
    let list = || {
        let mut all = controls(&client, &window).into_iter();
        all.find(|(name, _)| name == "Tasks").map(|(_, list)| list)
    };
    assert!(soon(|| list().is_some()));
    let list = list().unwrap();
    let kind = unsafe { list.CurrentControlType() }.unwrap();
    assert_eq!(kind, UIA_ListControlTypeId);
    let rows = || inside(&client, &list);
    let row = |name: &str| {
        rows()
            .into_iter()
            .find(|(found, _)| found.starts_with(name))
    };
    let selection = |row: &IUIAutomationElement| -> IUIAutomationSelectionItemPattern {
        unsafe { row.GetCurrentPatternAs(UIA_SelectionItemPatternId) }.unwrap()
    };
    let chosen = |name: &str| {
        row(name).is_some_and(|(_, row)| {
            unsafe { selection(&row).CurrentIsSelected() }.is_ok_and(|chosen| chosen.as_bool())
        })
    };
    let (name, second) = row("Task 1,").unwrap();
    assert_eq!(name, "Task 1, Today");
    let kind = unsafe { second.CurrentControlType() }.unwrap();
    assert_eq!(kind, UIA_ListItemControlTypeId);
    let full: IUIAutomationElement4 = second.cast().unwrap();
    let (place, count) = unsafe { (full.CurrentPositionInSet(), full.CurrentSizeOfSet()) };
    assert_eq!((place.unwrap(), count.unwrap()), (2, 1000));
    assert!(chosen("Task 1,") && !chosen("Task 0,"));
    // what is in the row
    let names: Vec<_> = inside(&client, &second)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names[0], "Task 1");

    unsafe { selection(&row("Task 0,").unwrap().1).Select() }.unwrap();
    assert!(soon(|| chosen("Task 0,") && !chosen("Task 1,")));

    // on to rows that were not there at first
    for next in 2..12 {
        let name = format!("Task {next},");
        // the list may still scroll, so keep the one that was found
        let mut found = None;
        let there = soon(|| {
            found = row(&name);
            found.is_some()
        });
        assert!(there, "{name}");
        let (_, row) = found.unwrap();
        let show = unsafe { row.GetCurrentPatternAs(UIA_ScrollItemPatternId) };
        let show: IUIAutomationScrollItemPattern = show.unwrap();
        unsafe { show.ScrollIntoView() }.unwrap();
    }
    assert!(soon(|| row("Task 0,").is_none()));
    assert!(window.clicked.try_recv().is_err());
}

#[test]
fn a_screen_reader_follows_the_chosen_row() {
    let (window, client) = (Window::new(), automation());
    window.post(CHOOSE);
    window.post(TAB);
    let focused = || {
        let mut all = controls(&client, &window).into_iter();
        let (_, list) = all.find(|(name, _)| name == "Tasks")?;
        let all = inside(&client, &list).into_iter();
        let mut all = all.filter(|(_, found)| {
            unsafe { found.CurrentHasKeyboardFocus() }.is_ok_and(|focus| focus.as_bool())
        });
        all.next().map(|(name, _)| name)
    };
    // the row, not only the list
    assert!(soon(
        || focused().is_some_and(|name| name == "Task 1, Today")
    ));
}

#[test]
fn a_screen_reader_follows_the_focus() {
    let (window, client) = (Window::new(), automation());
    let found = controls(&client, &window);
    let focused = |at: usize| {
        unsafe { found[at].1.CurrentHasKeyboardFocus() }
            .unwrap()
            .as_bool()
    };
    assert!(!focused(0) && !focused(1));
    window.post(TAB);
    assert!(soon(|| focused(0) && !focused(1)));
    window.post(TAB);
    assert!(soon(|| !focused(0) && focused(1)));
}

#[test]
fn a_screen_reader_knows_where_the_buttons_are() {
    let (window, client) = (Window::new(), automation());
    let save = controls(&client, &window).remove(0).1;
    let area = unsafe { save.CurrentBoundingRectangle() }.unwrap();
    // the window is at 100, 200
    let scale =
        f64::from(unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(window.hwnd()) }) / 96.0;
    let at = |place: f64, units: f64| (place + units * scale).round() as i32;
    assert_eq!((area.left, area.top), (at(100.0, 20.0), at(200.0, 20.0)));
    assert_eq!(area.bottom, at(200.0, 56.0));
}

#[test]
fn a_row_has_all_that_is_in_it() {
    let (window, client) = (Window::new(), automation());
    assert_eq!(controls(&client, &window).len(), 2);
    window.post(HIGH);
    let rows = || {
        let mut all = controls(&client, &window).into_iter();
        let list = all.find(|(name, _)| name == "High").map(|(_, list)| list);
        let rows = list.map(|list| inside(&client, &list)).unwrap_or_default();
        rows.into_iter().map(|(name, _)| name).collect::<Vec<_>>()
    };
    let all = ["Upper 0, Lower 0", "Upper 1, Lower 1", "Upper 2, Lower 2"];
    assert!(
        soon(|| all.iter().all(|row| rows().iter().any(|name| name == row))),
        "{:?}",
        rows()
    );
}

#[test]
fn a_screen_reader_opens_a_menu_and_chooses() {
    let (window, client) = (Window::new(), automation());
    assert_eq!(controls(&client, &window).len(), 2);
    window.post(LANGUAGE);
    let menu = || {
        let mut all = controls(&client, &window).into_iter();
        all.find(|(name, _)| name == "Language")
            .map(|(_, menu)| menu)
    };
    assert!(soon(|| menu().is_some()));
    let menu = menu().unwrap();
    let kind = unsafe { menu.CurrentControlType() }.unwrap();
    assert_eq!(kind, UIA_ComboBoxControlTypeId);
    let value = || {
        let value: IUIAutomationValuePattern =
            unsafe { menu.GetCurrentPatternAs(UIA_ValuePatternId) }.unwrap();
        unsafe { value.CurrentValue() }
            .unwrap()
            .display()
            .to_string()
    };
    assert_eq!(value(), "English");
    let button: IUIAutomationExpandCollapsePattern =
        unsafe { menu.GetCurrentPatternAs(UIA_ExpandCollapsePatternId) }.unwrap();
    let is = |state| unsafe { button.CurrentExpandCollapseState() } == Ok(state);
    assert!(is(ExpandCollapseState_Collapsed));
    // the list is in the menu, and the choices are in the list
    let options = || {
        let list = inside(&client, &menu).into_iter().next();
        list.map_or(Vec::new(), |(_, list)| inside(&client, &list))
    };
    assert_eq!(options().len(), 0);
    unsafe { button.Expand() }.unwrap();
    assert!(soon(|| is(ExpandCollapseState_Expanded)));
    let names: Vec<_> = options().into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["English", "Tiếng Việt", "中文"]);
    unsafe { button.Collapse() }.unwrap();
    assert!(soon(
        || is(ExpandCollapseState_Collapsed) && options().is_empty()
    ));

    unsafe { button.Expand() }.unwrap();
    assert!(soon(|| options().len() == 3));
    let second = &options()[1].1;
    let choice: IUIAutomationSelectionItemPattern =
        unsafe { second.GetCurrentPatternAs(UIA_SelectionItemPatternId) }.unwrap();
    assert!(!unsafe { choice.CurrentIsSelected() }.unwrap().as_bool());
    unsafe { choice.Select() }.unwrap();
    assert!(soon(|| value() == "Tiếng Việt"));
    assert!(is(ExpandCollapseState_Collapsed));
}

#[test]
fn a_screen_reader_says_once_what_an_icon_means() {
    let (window, client) = (Window::new(), automation());
    assert_eq!(controls(&client, &window).len(), 2);
    window.post(ICON);
    assert!(soon(|| controls(&client, &window).len() == 1));
    let (name, button) = controls(&client, &window).remove(0);
    assert_eq!(name, "Delete");
    let button: IUIAutomationElement6 = button.cast().unwrap();
    assert_eq!(unsafe { button.CurrentFullDescription() }.unwrap(), "");
}

#[test]
fn a_screen_reader_skips_a_picture_without_a_name() {
    let (window, client) = (Window::new(), automation());
    assert_eq!(controls(&client, &window).len(), 2);
    window.post(PICTURES);
    assert!(soon(|| controls(&client, &window).len() == 1));
    let (name, picture) = controls(&client, &window).remove(0);
    assert_eq!(name, "Ánh");
    let kind = unsafe { picture.CurrentControlType() }.unwrap();
    assert_eq!(kind, UIA_ImageControlTypeId);
}
