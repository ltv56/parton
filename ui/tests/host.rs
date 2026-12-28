//! A window that hands its messages to a [`Host`], on a desktop that nobody sees.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use parton_ui::{Color, Event, Field, Group, Host, Label, Slider, Switch, Theme};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BitBlt, GetDC, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow, ReleaseDC, SRCCOPY,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, SetFocus, SetKeyboardState, VIRTUAL_KEY, VK_A, VK_CONTROL, VK_DELETE, VK_DOWN,
    VK_END, VK_F, VK_F2, VK_HOME, VK_LEFT, VK_MENU, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE,
    VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowThreadProcessId,
    KillTimer, MSG, PM_REMOVE, PostMessageW, PostQuitMessage, RegisterClassW, SW_SHOW,
    SendMessageW, SetTimer, SetWindowsHookExW, ShowWindow, UnhookWindowsHookEx, WH_GETMESSAGE,
    WINDOW_EX_STYLE, WM_APP, WM_CHAR, WM_DPICHANGED, WM_DPICHANGED_AFTERPARENT, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEWHEEL, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSW, WS_POPUP,
};
use windows::core::w;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
#[path = "desktop/mod.rs"]
mod desktop;

use bitmap::Bitmap;

thread_local! {
    static HOST: RefCell<Option<Rc<Host<u32>>>> = const { RefCell::new(None) };
    /// The last key that the host left to the window.
    static KEY: Cell<usize> = const { Cell::new(0) };
    static FOCUS: Cell<usize> = const { Cell::new(0) };
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let host = HOST.with_borrow(Clone::clone);
    if let Some(answer) = host.and_then(|host| unsafe { host.message(msg, w.0, l.0) }) {
        return LRESULT(answer);
    }
    match msg {
        WM_KEYDOWN => KEY.set(w.0),
        WM_TIMER => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    LRESULT(0)
}

struct App {
    hwnd: HWND,
    host: Rc<Host<u32>>,
    on: bool,
    value: f64,
    row: usize,
}

impl App {
    /// A switch 1, a slider 2, a field 3 and a list 4.
    fn new() -> Self {
        desktop::own_desktop();
        let hwnd = unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                lpszClassName: w!("PartonHostTest"),
                ..Default::default()
            };
            // the second test finds it registered
            RegisterClassW(&class);
            let (style, name) = (WINDOW_EX_STYLE::default(), class.lpszClassName);
            let window = CreateWindowExW(
                style, name, None, WS_POPUP, 0, 0, 300, 400, None, None, None, None,
            );
            window.unwrap()
        };
        let host = Rc::new(Host::new(hwnd.0).unwrap());
        HOST.set(Some(host.clone()));
        let mut app = Self {
            hwnd,
            host,
            on: false,
            value: 50.0,
            row: 0,
        };
        app.show();
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetFocus(Some(hwnd));
        }
        app.events();
        app
    }

    fn show(&self) {
        self.host.show(|ui| {
            let list = ui.list(4, 1000, 30.0, |at| Label::new(format!("Dòng {at}")));
            Group::column()
                .with(Switch::new(1, "Bật", self.on))
                .with(Slider::new(2, "Cỡ", self.value).range(0.0, 100.0).step(1.0))
                .with(Field::new(3, "Tên"))
                .with(list.chosen("Các dòng", Some(self.row)))
        });
    }

    /// Everything that comes of the messages so far.
    fn events(&mut self) -> Vec<Event<u32>> {
        // long enough for the loop to go to sleep first
        unsafe { SetTimer(Some(self.hwnd), 1, 100, None) };
        let mut events = Vec::new();
        while let Some(event) = self.host.next_event().unwrap() {
            match event {
                Event::Clicked(1) => self.on = !self.on,
                Event::Value(2, value) => self.value = value,
                Event::Row(4, row) => self.row = row,
                _ => {}
            }
            self.show();
            events.push(event);
        }
        let _ = unsafe { KillTimer(Some(self.hwnd), 1) };
        events
    }

    fn post(&self, msg: u32, w: usize, l: isize) {
        unsafe { PostMessageW(Some(self.hwnd), msg, WPARAM(w), LPARAM(l)) }.unwrap();
    }

    fn key(&self, key: VIRTUAL_KEY) {
        self.post(WM_KEYDOWN, usize::from(key.0), 0);
    }
}

impl Drop for App {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.hwnd) }.unwrap();
        HOST.take();
    }
}

#[test]
fn a_click_comes_out_of_the_loop() {
    let mut app = App::new();
    let area = app.host.area(&1).unwrap();
    let scale = unsafe { GetDpiForWindow(app.hwnd) } as f32 / 96.0;
    let x = ((area.left + area.right) / 2.0 * scale) as isize;
    let y = ((area.top + area.bottom) / 2.0 * scale) as isize;
    app.post(WM_LBUTTONDOWN, 1, y << 16 | x);
    app.post(WM_LBUTTONUP, 0, y << 16 | x);
    assert_eq!(app.events(), [Event::Clicked(1)]);
    app.key(VK_SPACE);
    assert_eq!(app.events(), [Event::Clicked(1)]);
    assert!(!app.on);
}

#[test]
fn a_slider_and_a_list_say_what_was_chosen_before_they_say_that_it_was_used() {
    let mut app = App::new();
    app.key(VK_TAB);
    app.key(VK_TAB);
    app.key(VK_RIGHT);
    app.key(VK_RIGHT);
    assert_eq!(app.events(), [Event::Value(2, 52.0)]);
    app.key(VK_TAB);
    app.key(VK_TAB);
    app.key(VK_DOWN);
    app.key(VK_RETURN);
    assert_eq!(app.events(), [Event::Row(4, 1), Event::Clicked(4)]);
}

#[test]
fn a_field_says_that_its_text_changed() {
    let mut app = App::new();
    app.host.set_text(&3, "Ánh");
    assert_eq!(app.events(), []);
    for _ in 0..3 {
        app.key(VK_TAB);
        app.events();
    }
    let edit = unsafe { GetFocus() };
    assert_ne!(edit, app.hwnd);
    for (msg, letter) in [(WM_CHAR, 'a'), (WM_CHAR, 'ồ'), (WM_KEYDOWN, '\r')] {
        unsafe { PostMessageW(Some(edit), msg, WPARAM(letter as usize), LPARAM(0)) }.unwrap();
    }
    assert_eq!(app.events(), [Event::Typed(3), Event::Entered(3)]);
    // the Tab key selected the old text
    assert_eq!(app.host.text(&3), "aồ");
}

#[test]
fn the_last_change_before_the_end_is_not_lost() {
    let mut app = App::new();
    app.key(VK_TAB);
    app.key(VK_TAB);
    app.events();
    // both at once, as when the app was busy
    app.key(VK_RIGHT);
    app.post(WM_TIMER, 1, 0);
    assert_eq!(app.events(), [Event::Value(2, 51.0)]);
    app.key(VK_TAB);
    app.events();
    let edit = unsafe { GetFocus() };
    for letter in ['a', 'b'] {
        unsafe { PostMessageW(Some(edit), WM_CHAR, WPARAM(letter as usize), LPARAM(0)) }.unwrap();
    }
    app.post(WM_TIMER, 1, 0);
    assert_eq!(app.events(), [Event::Typed(3)]);
    assert_eq!(app.host.text(&3), "ab");
}

#[test]
fn a_list_that_scrolls_asks_for_the_rows_it_does_not_have() {
    let mut app = App::new();
    app.post(
        WM_MOUSEWHEEL,
        ((-120_i16 * 20) as u16 as usize) << 16,
        300 << 16 | 100,
    );
    // on a busy computer the first frame can come late
    let mut events = Vec::new();
    for _ in 0..10 {
        events.extend(app.events());
        if !events.is_empty() {
            break;
        }
    }
    assert!(
        !events.is_empty() && events.iter().all(|event| *event == Event::Show),
        "{events:?}"
    );
}

#[test]
fn it_asks_once_and_does_not_spin_when_the_app_shows_nothing() {
    let app = App::new();
    let far = ((-120_i16 * 20) as u16 as usize) << 16;
    app.post(WM_MOUSEWHEEL, far, 300 << 16 | 100);
    unsafe { SetTimer(Some(app.hwnd), 1, 100, None) };
    let mut asked = 0;
    while app.host.next_event().unwrap().is_some() {
        asked += 1;
        assert!(asked < 100, "it never sleeps");
    }
    assert_eq!(asked, 1);
}

#[test]
fn a_key_that_no_control_wants_comes_out_of_the_loop() {
    let mut app = App::new();
    app.key(VK_DELETE);
    let delete = Event::Key(VK_DELETE.0);
    assert_eq!(app.events(), [delete]);
    // the window hears of it too
    assert_eq!(KEY.get(), usize::from(VK_DELETE.0));
    // the slider takes it
    app.key(VK_TAB);
    app.key(VK_TAB);
    app.key(VK_END);
    assert_eq!(app.events(), [Event::Value(2, 100.0)]);
    // these only go with others
    app.key(VK_CONTROL);
    app.key(VK_SHIFT);
    assert_eq!(app.events(), []);
}

#[test]
fn a_key_for_the_app_waits_for_the_row_before_it() {
    let mut app = App::new();
    app.host.focus(&4);
    app.key(VK_DOWN);
    app.key(VK_DELETE);
    assert_eq!(app.events(), [Event::Row(4, 1), Event::Key(VK_DELETE.0)]);
}

#[test]
fn the_app_gets_every_key_that_no_control_uses() {
    let mut app = App::new();
    let told = |key: VIRTUAL_KEY| Event::Key(key.0);
    // nothing has the focus
    for key in [VK_RETURN, VK_SPACE, VK_LEFT] {
        app.key(key);
        assert_eq!(app.events(), [told(key)]);
        assert_eq!(KEY.replace(0), usize::from(key.0));
    }
    // Enter does nothing on a slider, and the arrows do nothing on a switch
    app.host.focus(&2);
    app.key(VK_RETURN);
    app.key(VK_LEFT);
    assert_eq!(app.events(), [told(VK_RETURN), Event::Value(2, 49.0)]);
    app.host.focus(&1);
    app.key(VK_RIGHT);
    app.key(VK_RETURN);
    assert_eq!(app.events(), [told(VK_RIGHT), Event::Clicked(1)]);
    app.host.focus(&4);
    app.key(VK_LEFT);
    assert_eq!(app.events(), [told(VK_LEFT)]);
}

#[test]
fn a_key_that_scrolls_is_not_for_the_app() {
    let mut app = App::new();
    app.key(VK_END);
    // nothing is left to scroll, but the key is still the one for it
    app.key(VK_END);
    let events = app.events();
    assert!(
        events.iter().all(|event| *event == Event::Show),
        "{events:?}"
    );
}

#[test]
fn enter_is_for_the_text_before_it() {
    let mut app = App::new();
    app.host.focus(&3);
    app.events();
    let edit = unsafe { GetFocus() };
    // all at once, as from a barcode scanner
    for (msg, letter) in [(WM_CHAR, 'a'), (WM_KEYDOWN, '\r'), (WM_CHAR, 'b')] {
        unsafe { PostMessageW(Some(edit), msg, WPARAM(letter as usize), LPARAM(0)) }.unwrap();
    }
    assert_eq!(app.host.next_event().unwrap(), Some(Event::Typed(3)));
    assert_eq!(app.host.next_event().unwrap(), Some(Event::Entered(3)));
    assert_eq!(app.host.text(&3), "a");
    assert_eq!(app.events(), [Event::Typed(3)]);
    assert_eq!(app.host.text(&3), "ab");
}

#[test]
fn the_focus_moves_before_the_next_key() {
    /// Where a real key would go when the loop takes the message after the Tab key.
    unsafe extern "system" fn look(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        let message = unsafe { &*(l.0 as *const MSG) };
        if message.message == WM_APP && w.0 == PM_REMOVE.0 as usize {
            FOCUS.set(unsafe { GetFocus() }.0 as usize);
        }
        unsafe { CallNextHookEx(None, code, w, l) }
    }
    let mut app = App::new();
    let thread = unsafe { GetWindowThreadProcessId(app.hwnd, None) };
    let hook = unsafe { SetWindowsHookExW(WH_GETMESSAGE, Some(look), None, thread) }.unwrap();
    let post = |to: HWND, msg: u32, w: usize| {
        unsafe { PostMessageW(Some(to), msg, WPARAM(w), LPARAM(0)) }.unwrap();
    };
    let window = app.hwnd;
    app.host.focus(&2);
    app.events();
    // into the field
    post(window, WM_KEYDOWN, usize::from(VK_TAB.0));
    post(window, WM_APP, 0);
    app.events();
    let edit = unsafe { GetFocus() };
    assert_ne!(edit, window);
    assert_eq!(FOCUS.get(), edit.0 as usize);
    // out of it
    post(edit, WM_KEYDOWN, usize::from(VK_TAB.0));
    post(edit, WM_APP, 0);
    app.events();
    assert_eq!(FOCUS.get(), window.0 as usize);
    // the app does it
    app.host.focus(&3);
    post(window, WM_APP, 0);
    app.events();
    assert_eq!(FOCUS.get(), edit.0 as usize);
    unsafe { UnhookWindowsHookEx(hook) }.unwrap();
}

#[test]
fn a_field_keeps_the_keys_that_it_needs() {
    let mut app = App::new();
    app.host.set_text(&3, "Ánh");
    app.host.focus(&3);
    app.show();
    app.events();
    let edit = unsafe { GetFocus() };
    assert_ne!(edit, app.hwnd);
    let press = |key: VIRTUAL_KEY| {
        let key = WPARAM(usize::from(key.0));
        unsafe { PostMessageW(Some(edit), WM_KEYDOWN, key, LPARAM(0)) }.unwrap();
    };
    press(VK_HOME);
    press(VK_DELETE);
    press(VK_F2);
    // what was typed comes first, so that a shortcut can save it
    assert_eq!(app.events(), [Event::Typed(3), Event::Key(VK_F2.0)]);
    assert_eq!(app.host.text(&3), "nh");
    // Ctrl is down for the loop, which reads the state of the keys when it takes a message
    let mut keys = [0; 256];
    keys[usize::from(VK_CONTROL.0)] = 0x80;
    unsafe { SetKeyboardState(&keys) }.unwrap();
    press(VK_A);
    press(VK_F);
    assert_eq!(app.events(), [Event::Key(VK_F.0)]);
    keys[usize::from(VK_MENU.0)] = 0x80;
    unsafe { SetKeyboardState(&keys) }.unwrap();
    // AltGr, which some keyboards need for letters
    press(VK_F);
    assert_eq!(app.events(), []);
    unsafe { SetKeyboardState(&[0; 256]) }.unwrap();
}

#[test]
fn the_app_can_put_the_focus_on_a_control() {
    let mut app = App::new();
    app.host.focus(&1);
    app.key(VK_SPACE);
    assert_eq!(app.events(), [Event::Clicked(1)]);
    // no such control
    app.host.focus(&9);
    app.key(VK_SPACE);
    assert_eq!(app.events(), [Event::Clicked(1)]);
}

#[test]
fn it_asks_for_the_theme_again_when_windows_has_new_colours() {
    let mut app = App::new();
    let asked = Rc::new(Cell::new(0));
    let count = asked.clone();
    app.host.set_theme(move || {
        count.set(count.get() + 1);
        Theme {
            accent: Color::rgb(count.get()),
            ..Theme::dark()
        }
    });
    assert_eq!(app.events(), [Event::Show]);
    unsafe { SendMessageW(app.hwnd, WM_SETTINGCHANGE, None, None) };
    assert_eq!(app.events(), [Event::Show]);
    assert_eq!(asked.get(), 2);
}

/// The window as it is drawn now.
fn picture(app: &App) -> Vec<u32> {
    let bitmap = Bitmap::new(300, 400);
    unsafe {
        let _ = RedrawWindow(Some(app.hwnd), None, None, RDW_INVALIDATE | RDW_UPDATENOW);
        let dc = GetDC(Some(app.hwnd));
        BitBlt(bitmap.dc, 0, 0, 300, 400, Some(dc), 0, 0, SRCCOPY).unwrap();
        ReleaseDC(Some(app.hwnd), dc);
    }
    bitmap.pixels()
}

#[test]
fn a_window_inside_another_one_draws_in_its_new_scale() {
    let app = App::new();
    let right = picture(&app);
    let dpi = unsafe { GetDpiForWindow(app.hwnd) } as usize * 2;
    let same = RECT {
        right: 300,
        bottom: 400,
        ..Default::default()
    };
    // now it draws in a scale that its window does not have
    unsafe {
        let same = LPARAM(&raw const same as isize);
        SendMessageW(
            app.hwnd,
            WM_DPICHANGED,
            Some(WPARAM(dpi << 16 | dpi)),
            Some(same),
        );
    }
    assert!(picture(&app) != right);
    // all that a child hears when its parent moves to another monitor
    unsafe { SendMessageW(app.hwnd, WM_DPICHANGED_AFTERPARENT, None, None) };
    assert!(picture(&app) == right);
}
