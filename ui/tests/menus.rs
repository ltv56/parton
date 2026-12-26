//! The window of a menu, on a desktop that nobody sees.

use std::time::{Duration, Instant};

use parton::animations_enabled;
use parton_ui::{Button, Group, Key, Menu, Menus, Theme, Ui};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumThreadWindows, GW_OWNER,
    GetClassNameW, GetWindow, GetWindowRect, IsWindow, IsWindowVisible, MA_NOACTIVATE, MSG,
    PM_REMOVE, PeekMessageW, PostMessageW, RegisterClassW, SW_SHOW, SWP_NOSIZE, SWP_NOZORDER,
    SendMessageW, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WNDCLASSW, WS_POPUP,
};
use windows::core::{BOOL, w};

#[path = "desktop/mod.rs"]
mod desktop;

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

struct App {
    hwnd: HWND,
    ui: Ui<u32>,
    menus: Menus<u32>,
    count: usize,
    chosen: usize,
    now: Instant,
}

impl App {
    fn new(count: usize, chosen: usize) -> Self {
        desktop::own_desktop();
        let hwnd = unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                lpszClassName: w!("PartonMenusTest"),
                ..Default::default()
            };
            // the second test finds it registered
            RegisterClassW(&class);
            let (style, name) = (WINDOW_EX_STYLE::default(), class.lpszClassName);
            let window = CreateWindowExW(
                style, name, None, WS_POPUP, 100, 100, 300, 200, None, None, None, None,
            );
            window.unwrap()
        };
        let now = Instant::now();
        let mut ui = Ui::new(Theme::light());
        ui.set_size((300.0, 200.0), now);
        let menus = Menus::new(hwnd.0);
        let mut app = Self {
            hwnd,
            ui,
            menus,
            count,
            chosen,
            now,
        };
        app.show();
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetFocus(Some(hwnd));
        }
        app.ui.set_active(true);
        app.run();
        app
    }

    fn show(&mut self) {
        let menu = Menu::new(1, "Số", Some(self.chosen));
        let menu = (0..self.count).fold(menu, |menu, at| menu.choice(format!("Số {at}")));
        let column = Group::column().with(menu).with(Button::new(2, "Lưu"));
        self.ui.show(column, self.now);
    }

    /// What the loop of an app does, until nothing moves.
    fn run(&mut self) {
        let mut message = MSG::default();
        loop {
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&message) };
            }
            let changes = self.menus.update(&mut self.ui, self.now);
            if let Some((_, row)) = self.ui.new_row() {
                self.chosen = row;
                self.show();
            }
            let Some(changes) = changes else {
                assert!(!self.menus.needs_frame());
                return;
            };
            changes.apply().unwrap();
            self.now += Duration::from_millis(100);
        }
    }

    fn open(&mut self) -> HWND {
        let area = self.ui.area(&1).unwrap();
        let at = (area.left + 5.0, area.top + 5.0);
        self.ui.mouse_down(at, self.now);
        self.ui.mouse_up(at, self.now);
        self.run();
        self.popup().unwrap()
    }

    fn popup(&self) -> Option<HWND> {
        // Only the windows of this thread: those of other tests come and go in the middle of a search.
        unsafe extern "system" fn found(window: HWND, popup: LPARAM) -> BOOL {
            let mut name = [0; 16];
            unsafe {
                let length = GetClassNameW(window, &mut name) as usize;
                let is_popup = name[..length] == *w!("PartonMenu").as_wide();
                if is_popup {
                    *(popup.0 as *mut Option<HWND>) = Some(window);
                }
                (!is_popup).into()
            }
        }
        let mut popup = None;
        let into = LPARAM(&raw mut popup as isize);
        // it says false when it was stopped, so when there is one
        let _ = unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(found), into) };
        popup.filter(|popup| unsafe { GetWindow(*popup, GW_OWNER) } == Ok(self.hwnd))
    }

    /// In pixels from the top left corner of the popup.
    fn mouse(&mut self, messages: &[u32], (x, y): (i32, i32)) {
        let popup = self.popup().unwrap();
        for message in messages {
            let at = LPARAM(((y << 16) | (x & 0xFFFF)) as isize);
            unsafe { PostMessageW(Some(popup), *message, WPARAM(0), at) }.unwrap();
        }
        self.run();
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

fn place(window: HWND) -> RECT {
    let mut place = RECT::default();
    unsafe { GetWindowRect(window, &mut place) }.unwrap();
    place
}

const CLICK: [u32; 3] = [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP];

/// The middle of a row, when none is scrolled away.
fn row(popup: HWND, rows: i32, row: i32) -> (i32, i32) {
    let place = place(popup);
    let (width, height) = (place.right - place.left, place.bottom - place.top);
    (width / 2, height / 2 + 36 * row - 18 * (rows - 1))
}

#[test]
fn it_opens_without_taking_the_keyboard() {
    let mut app = App::new(4, 1);
    assert_eq!(app.popup(), None);
    let popup = app.open();
    assert!(unsafe { IsWindowVisible(popup) }.as_bool());
    assert_eq!(unsafe { GetFocus() }, app.hwnd);
    assert_eq!(unsafe { GetCapture() }, popup);
    let answer = unsafe { SendMessageW(popup, WM_MOUSEACTIVATE, None, None) };
    assert_eq!(answer.0, MA_NOACTIVATE as isize);
    assert!(app.ui.escape(app.now));
    app.run();
    assert!(!unsafe { IsWindow(Some(popup)) }.as_bool());
    assert_eq!(app.popup(), None);
}

#[test]
fn a_click_chooses() {
    let mut app = App::new(4, 1);
    let popup = app.open();
    app.mouse(&CLICK, row(popup, 4, 3));
    assert_eq!(app.chosen, 3);
    assert_eq!(app.popup(), None);
    // it can open again
    let popup = app.open();
    app.mouse(&CLICK, row(popup, 4, 0));
    assert_eq!(app.chosen, 0);
}

#[test]
fn a_click_outside_only_closes_it() {
    let mut app = App::new(4, 1);
    app.open();
    app.mouse(&CLICK, (-50, -20));
    assert_eq!((app.chosen, app.popup()), (1, None));
}

#[test]
fn the_keyboard_goes_on_from_the_mouse() {
    let mut app = App::new(4, 0);
    let popup = app.open();
    app.mouse(&[WM_MOUSEMOVE], row(popup, 4, 1));
    app.ui.key(Key::Down);
    app.run();
    app.ui.press_focused(app.now);
    app.run();
    assert_eq!(app.chosen, 2);
}

#[test]
fn a_long_one_shows_what_is_chosen() {
    let mut app = App::new(500, 300);
    let popup = app.open();
    let area = place(popup);
    assert!(area.bottom - area.top < 3000);
    // somewhere in the middle there is a row close to that one
    let middle = ((area.right - area.left) / 2, (area.bottom - area.top) / 2);
    app.mouse(&CLICK, middle);
    assert!((250..350).contains(&app.chosen), "{}", app.chosen);
}

#[test]
fn it_goes_when_the_window_moves_or_goes_away() {
    let mut app = App::new(4, 0);
    let popup = app.open();
    let flags = SWP_NOSIZE | SWP_NOZORDER;
    unsafe { SetWindowPos(app.hwnd, None, 130, 140, 0, 0, flags) }.unwrap();
    app.run();
    assert!(!unsafe { IsWindow(Some(popup)) }.as_bool());
    let popup = app.open();
    app.menus = Menus::new(app.hwnd.0);
    assert!(!unsafe { IsWindow(Some(popup)) }.as_bool());
}

#[test]
fn it_comes_out_of_the_button() {
    let mut app = App::new(4, 0);
    let area = app.ui.area(&1).unwrap();
    let at = (area.left + 5.0, area.top + 5.0);
    app.ui.mouse_down(at, app.now);
    app.ui.mouse_up(at, app.now);
    let mut tops = Vec::new();
    for _ in 0..20 {
        if let Some(changes) = app.menus.update(&mut app.ui, app.now) {
            changes.apply().unwrap();
        }
        tops.push(place(app.popup().unwrap()).top);
        app.now += Duration::from_millis(16);
    }
    assert!(tops.is_sorted(), "{tops:?}");
    // then it stays, and costs nothing more
    assert_eq!(tops[10..].iter().max(), tops[10..].iter().min());
    assert!(!app.menus.needs_frame());
    let way = tops[19] - tops[0];
    assert_eq!(way > 0, animations_enabled(), "{tops:?}");
    assert!(way < 20, "{tops:?}");
}
