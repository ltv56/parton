//! Text fields: real edit controls in a window on a desktop that nobody sees.

use std::cell::Cell;
use std::time::{Duration, Instant};

use parton::{Frame, Surface};
use parton_ui::{Button, Color, Field, FieldEvent, Fields, Group, Theme, Ui};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;
use windows::Win32::Graphics::Gdi::{
    BitBlt, GetDC, InvalidateRect, MapWindowPoints, ReleaseDC, SRCCOPY, UpdateWindow,
};
use windows::Win32::UI::Controls::{
    EM_GETFIRSTVISIBLELINE, EM_GETLINECOUNT, EM_GETPASSWORDCHAR, EM_GETSEL, EM_SETSEL, EM_UNDO,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, IsWindowEnabled, SetFocus, SetKeyboardState, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE,
    VK_RETURN, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowExW, GetClientRect,
    GetParent, IsWindow, IsWindowVisible, MSG, PM_REMOVE, PeekMessageW, PostMessageW,
    RegisterClassW, SW_SHOW, SendMessageW, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WM_CHAR,
    WM_GETFONT, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEWHEEL, WNDCLASSW, WS_POPUP,
};
use windows::core::w;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
#[path = "desktop/mod.rs"]
mod desktop;
use bitmap::Bitmap;

thread_local! {
    /// How often the window heard of the wheel.
    static WHEELS: Cell<u32> = const { Cell::new(0) };
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_MOUSEWHEEL {
        WHEELS.with(|wheels| wheels.set(wheels.get() + 1));
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

struct App {
    hwnd: HWND,
    ui: Ui<u32>,
    fields: Fields<u32>,
    /// The keys that the window itself got.
    keys: Vec<VIRTUAL_KEY>,
}

impl App {
    /// The fields 1 and 2 with the button 3 between them.
    fn new() -> Self {
        desktop::own_desktop();
        let hwnd = unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                lpszClassName: w!("PartonFieldTest"),
                ..Default::default()
            };
            // the second test finds it registered
            RegisterClassW(&class);
            let (style, name) = (WINDOW_EX_STYLE::default(), class.lpszClassName);
            let window = CreateWindowExW(
                style, name, None, WS_POPUP, 0, 0, 300, 200, None, None, None, None,
            );
            window.unwrap()
        };
        let mut ui = Ui::new(Theme::dark());
        ui.set_size((300.0, 200.0), Instant::now());
        let mut app = Self {
            fields: Fields::new(hwnd.0),
            hwnd,
            ui,
            keys: Vec::new(),
        };
        app.show(&[1, 2]);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetFocus(Some(hwnd));
        }
        app.run();
        app
    }

    fn show(&mut self, fields: &[u32]) {
        let mut column = Group::column().padding(20.0);
        for id in fields {
            column = column.with(Field::new(*id, format!("Ô {id}")));
            if *id == 1 {
                column = column.with(Button::new(3, "Lưu"));
            }
        }
        self.ui.show(column, Instant::now());
    }

    /// What the loop of an app does.
    fn run(&mut self) {
        let mut message = MSG::default();
        loop {
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                if message.message == WM_KEYDOWN && message.hwnd == self.hwnd {
                    self.keys.push(VIRTUAL_KEY(message.wParam.0 as u16));
                }
                unsafe {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            match self.fields.update(&mut self.ui) {
                Some(changes) => changes.apply(),
                None => return,
            }
        }
    }

    /// The edit controls, from top to bottom.
    fn edits(&self) -> Vec<HWND> {
        let mut edits = Vec::new();
        let mut host = None;
        while let Ok(next) =
            unsafe { FindWindowExW(Some(self.hwnd), host, w!("PartonField"), None) }
        {
            edits.push(unsafe { FindWindowExW(Some(next), None, w!("EDIT"), None) }.unwrap());
            host = Some(next);
        }
        edits.sort_by_key(|edit| self.place(*edit).top);
        edits
    }

    /// In the window.
    fn place(&self, edit: HWND) -> RECT {
        let mut place = RECT::default();
        unsafe {
            GetClientRect(edit, &mut place).unwrap();
            let points = std::slice::from_raw_parts_mut((&raw mut place).cast::<POINT>(), 2);
            MapWindowPoints(Some(edit), Some(self.hwnd), points);
        }
        place
    }

    fn write(&mut self, edit: HWND, text: &str) {
        for part in text.encode_utf16() {
            unsafe { PostMessageW(Some(edit), WM_CHAR, WPARAM(part.into()), LPARAM(1)) }.unwrap();
        }
        self.run();
    }

    fn key(&mut self, edit: HWND, key: VIRTUAL_KEY) {
        let key = WPARAM(key.0.into());
        unsafe { PostMessageW(Some(edit), WM_KEYDOWN, key, LPARAM(1)) }.unwrap();
        self.run();
    }

    fn click(&mut self, id: u32) -> Option<u32> {
        let area = self.ui.area(&id).unwrap();
        // on the frame, beside the text
        let at = (area.left + 4.0, area.top + 4.0);
        assert!(self.ui.mouse_down(at, Instant::now()));
        let clicked = self.ui.mouse_up(at, Instant::now());
        self.run();
        clicked
    }

    fn events(&mut self) -> Vec<(u32, FieldEvent)> {
        std::iter::from_fn(|| self.fields.event()).collect()
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// What is on the screen, if anyone saw this desktop.
fn picture(edit: HWND) -> Bitmap {
    let bitmap = Bitmap::new(234, 16);
    unsafe {
        let _ = UpdateWindow(edit);
        let dc = GetDC(Some(edit));
        BitBlt(bitmap.dc, 0, 0, 234, 16, Some(dc), 0, 0, SRCCOPY).unwrap();
        ReleaseDC(Some(edit), dc);
    }
    bitmap
}

fn focus() -> HWND {
    unsafe { GetFocus() }
}

#[test]
fn the_app_hears_what_the_user_writes() {
    let mut app = App::new();
    let edits = app.edits();
    assert_eq!(app.events(), []);
    app.write(edits[0], "Tiếng Việt 日本");
    app.write(edits[1], "x");
    assert_eq!(
        app.events(),
        [(1, FieldEvent::Changed), (2, FieldEvent::Changed)]
    );
    assert_eq!(app.fields.text(&1), "Tiếng Việt 日本");
    assert_eq!(app.fields.text(&2), "x");
    assert_eq!(app.fields.text(&7), "");
    app.key(edits[0], VK_RETURN);
    assert_eq!(app.events(), [(1, FieldEvent::Entered)]);
    assert_eq!(app.fields.text(&1), "Tiếng Việt 日本");
}

#[test]
fn the_app_can_write_too() {
    let mut app = App::new();
    app.fields.set_text(&1, "một");
    app.run();
    assert_eq!(app.fields.text(&1), "một");
    // before there is an edit control for it
    app.show(&[1, 5]);
    app.fields.set_text(&5, "năm");
    assert_eq!(app.fields.text(&5), "năm");
    app.run();
    assert_eq!(app.edits().len(), 2);
    assert_eq!(app.fields.text(&5), "năm");
    assert_eq!(app.fields.text(&1), "một");
    assert_eq!(app.events(), []);
}

#[test]
fn the_text_is_inside_the_frame() {
    let mut app = App::new();
    let inside = |app: &App, id: u32, edit: HWND| {
        let (area, text) = (app.ui.area(&id).unwrap(), app.place(edit));
        assert_eq!((text.left, text.right), (33, 267));
        let (above, below) = (text.top - area.top as i32, area.bottom as i32 - text.bottom);
        assert!(above.abs_diff(below) <= 1 && above > 0, "{above} {below}");
        text.bottom - text.top
    };
    let edits = app.edits();
    let line = inside(&app, 1, edits[0]);
    inside(&app, 2, edits[1]);
    assert!((16..24).contains(&line), "{line}");
    assert!(unsafe { IsWindowVisible(edits[0]) }.as_bool());

    app.ui.set_theme(
        Theme {
            font_size: 20.0,
            ..Theme::dark()
        },
        Instant::now(),
    );
    app.run();
    assert_eq!(app.edits(), edits);
    assert!(inside(&app, 1, edits[0]) > line + 4);
}

#[test]
fn a_click_on_the_frame_puts_the_keyboard_in() {
    let mut app = App::new();
    let edits = app.edits();
    assert_eq!(focus(), app.hwnd);
    assert_eq!(app.click(2), None);
    assert_eq!(focus(), edits[1]);
    assert_eq!(app.click(3), Some(3));
    assert_eq!(focus(), app.hwnd);
    // right into the text
    for msg in [WM_LBUTTONDOWN, WM_LBUTTONUP] {
        unsafe { PostMessageW(Some(edits[0]), msg, WPARAM(0), LPARAM(0)) }.unwrap();
    }
    app.run();
    assert_eq!(focus(), edits[0]);
    app.run();
    assert_eq!(focus(), edits[0]);
    assert_eq!(app.ui.press_focused(Instant::now()), None);
}

#[test]
fn tab_goes_in_and_out() {
    let mut app = App::new();
    let edits = app.edits();
    app.ui.focus_next(false);
    app.run();
    assert_eq!(focus(), edits[0]);
    app.key(edits[0], VK_TAB);
    assert_eq!(focus(), app.hwnd);
    assert_eq!(app.ui.press_focused(Instant::now()), Some(3));
    app.ui.focus_next(false);
    app.run();
    assert_eq!(focus(), edits[1]);
    let mut keys = [0; 256];
    keys[VK_SHIFT.0 as usize] = 0x80;
    unsafe { SetKeyboardState(&keys) }.unwrap();
    app.key(edits[1], VK_TAB);
    unsafe { SetKeyboardState(&[0; 256]) }.unwrap();
    assert_eq!(focus(), app.hwnd);
    assert_eq!(app.ui.press_focused(Instant::now()), Some(3));
    assert_eq!(app.fields.text(&1) + &app.fields.text(&2), "");

    // Escape is for the window.
    app.keys.clear();
    app.key(edits[0], VK_ESCAPE);
    assert_eq!(app.keys, [VK_ESCAPE]);
}

/// From where to where the text is selected.
fn selected(edit: HWND) -> (usize, usize) {
    let both = unsafe { SendMessageW(edit, EM_GETSEL, None, None) }.0 as usize;
    (both & 0xFFFF, both >> 16)
}

#[test]
fn the_tab_key_selects_the_text() {
    let mut app = App::new();
    let edits = app.edits();
    app.fields.set_text(&1, "Ánh");
    app.fields.set_text(&2, "Minh");
    app.ui.focus_next(false);
    app.run();
    assert_eq!(selected(edits[0]), (0, 3));
    app.ui.focus_next(false);
    app.ui.focus_next(false);
    app.run();
    assert_eq!(focus(), edits[1]);
    assert_eq!(selected(edits[1]), (0, 4));
}

#[test]
fn a_click_or_another_window_leaves_the_selection_alone() {
    let mut app = App::new();
    let edits = app.edits();
    app.fields.set_text(&1, "Ánh");
    app.click(1);
    assert_eq!(focus(), edits[0]);
    assert_eq!(selected(edits[0]), (0, 0));
    app.ui.focus_next(false);
    app.ui.focus_next(true);
    app.run();
    unsafe { SendMessageW(edits[0], EM_SETSEL, Some(WPARAM(1)), Some(LPARAM(2))) };
    // Windows does this when the user comes back from another window
    unsafe { SetFocus(Some(app.hwnd)) }.unwrap();
    app.run();
    assert_eq!(focus(), edits[0]);
    assert_eq!(selected(edits[0]), (1, 2));
}

#[test]
fn it_goes_with_its_frame() {
    let mut app = App::new();
    let edits = app.edits();
    app.click(1);
    app.show(&[2]);
    app.run();
    assert_eq!(app.edits(), [edits[1]]);
    assert!(!unsafe { IsWindow(Some(edits[0])) }.as_bool());
    assert_eq!(focus(), app.hwnd);
    app.fields = Fields::new(app.hwnd.0);
    assert_eq!(app.edits(), []);
    // The window can go first.
    app.run();
    assert_eq!(app.edits().len(), 1);
    unsafe { DestroyWindow(app.hwnd) }.unwrap();
    assert_eq!(app.fields.text(&2), "");
    if let Some(changes) = app.fields.update(&mut app.ui) {
        changes.apply();
    }
}

#[test]
fn it_takes_no_keyboard_that_is_elsewhere() {
    let mut app = App::new();
    app.click(1);
    let _ = unsafe { SetFocus(None) };
    app.run();
    assert!(focus().is_invalid());
    // Windows gives it to the window when the user comes back.
    let _ = unsafe { SetFocus(Some(app.hwnd)) };
    app.run();
    assert_eq!(focus(), app.edits()[0]);
}

#[test]
fn it_has_the_colours_of_the_theme() {
    let mut app = App::new();
    let theme = Theme {
        field: Color::rgb(0x102030),
        on_window: Color::rgb(0xFF0000),
        ..Theme::dark()
    };
    app.ui.set_theme(theme, Instant::now());
    app.fields.set_text(&1, "██");
    app.click(1);
    let edit = app.edits()[0];
    let seen = || {
        let bitmap = picture(edit);
        assert_eq!(bitmap.pixel(200, 5), 0x102030);
        // the letters start at the left edge
        assert_ne!(bitmap.pixel(1, 8), 0x102030);
        bitmap.pixel(6, 8)
    };
    assert_eq!(seen(), 0xFF0000);
    unsafe { SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))) };
    assert_ne!(seen(), 0xFF0000);
    // It is painted as a whole, and not only when something is written.
    let _ = unsafe { InvalidateRect(Some(edit), None, true) };
    assert_ne!(seen(), 0xFF0000);
}

#[test]
fn the_frame_shows_which_one_has_the_keyboard() {
    const ACCENT: u32 = 0x00FF00;
    let mut app = App::new();
    let theme = Theme {
        accent: Color::rgb(ACCENT),
        ..Theme::dark()
    };
    app.ui.set_theme(theme, Instant::now());
    app.run();
    // the fields that have a green edge
    let lit = |app: &App| {
        let bitmap = Bitmap::new(300, 200);
        let surface = Surface::new(96.0).unwrap();
        let draw = |frame: &Frame| {
            let target: &ID2D1DCRenderTarget = frame.as_interface();
            unsafe { target.Clear(Some(&Default::default())) };
            app.ui.draw(frame, Instant::now())
        };
        bitmap.draw(&surface, draw).unwrap();
        let on_edge = |id: &u32| bitmap.pixel(150, app.ui.area(id).unwrap().top as u32) == ACCENT;
        [1, 2].into_iter().filter(on_edge).collect::<Vec<_>>()
    };
    assert_eq!(lit(&app), []);
    app.click(2);
    // The keyboard is in the edit control now, so the window hears that it lost it.
    app.ui.set_active(false);
    app.run();
    assert_eq!(lit(&app), [2]);
    assert!(!app.ui.needs_frame());
    let _ = unsafe { SetFocus(None) };
    app.run();
    assert!(app.ui.needs_frame());
    assert_eq!(lit(&app), []);
}

#[test]
fn a_hint_is_there_until_something_is_written() {
    let mut app = App::new();
    let edit = app.edits()[0];
    let theme = Theme {
        field: Color::rgb(0),
        on_window: Color::rgb(0xFF0000),
        hint: Color::rgb(0x0000FF),
        ..Theme::dark()
    };
    app.ui.set_theme(theme, Instant::now());
    let show = |app: &mut App, hint: &str| {
        app.ui.show(Field::new(1, "Tên").hint(hint), Instant::now());
        app.run();
    };
    // the colour in the middle of a block
    let seen = || picture(edit).pixel(6, 8);
    show(&mut app, "██");
    assert_eq!(seen(), 0x0000FF);
    app.write(edit, "i");
    assert_eq!(seen(), 0);
    app.write(edit, "\u{8}");
    assert_eq!(app.fields.text(&1), "");
    assert_eq!(seen(), 0x0000FF);
    app.fields.set_text(&1, "██");
    assert_eq!(seen(), 0xFF0000);
    app.fields.set_text(&1, "");
    assert_eq!(seen(), 0x0000FF);
    show(&mut app, "");
    assert_eq!(seen(), 0);
}

#[test]
fn a_hint_does_not_look_like_a_text() {
    for theme in [Theme::light(), Theme::dark(), Theme::contrast()] {
        assert_ne!(theme.hint, theme.on_window);
        assert_ne!(theme.hint, theme.field);
    }
}

#[test]
fn a_password_is_not_shown() {
    let mut app = App::new();
    let edit = app.edits()[0];
    let show = |app: &mut App, field: Field<u32>| {
        app.ui.show(field, Instant::now());
        app.run();
        unsafe { SendMessageW(edit, EM_GETPASSWORDCHAR, None, None) }.0
    };
    app.write(edit, "bí mật");
    assert_eq!(
        show(&mut app, Field::new(1, "Mật khẩu").password()),
        '●' as isize
    );
    assert_eq!(app.fields.text(&1), "bí mật");
    let dots = picture(edit).pixels().to_vec();
    app.fields.set_text(&1, "khác ừ");
    assert!(
        picture(edit).pixels() == dots,
        "the letters can be told apart"
    );
    // for a look at it
    assert_eq!(show(&mut app, Field::new(1, "Mật khẩu")), 0);
    assert!(picture(edit).pixels() != dots);
    assert_eq!(app.edits(), [edit]);
    assert_eq!(app.fields.text(&1), "khác ừ");
}

#[test]
fn one_that_is_off_lets_nobody_in() {
    let mut app = App::new();
    let edit = app.edits()[0];
    let show = |app: &mut App, on| {
        let field = Field::new(1, "Tên").enabled(on);
        let row = Group::row().with(field).with(Button::new(3, "Lưu"));
        app.ui.show(row, Instant::now());
        app.run();
    };
    let theme = Theme {
        field: Color::rgb(0),
        on_window: Color::rgb(0xC80000),
        ..Theme::dark()
    };
    app.ui.set_theme(theme, Instant::now());
    app.fields.set_text(&1, "██");
    let ink = || picture(edit).pixel(6, 8);
    show(&mut app, true);
    app.click(1);
    assert_eq!((focus(), ink()), (edit, 0xC80000));

    show(&mut app, false);
    assert_eq!((focus(), ink()), (app.hwnd, 0x540000));
    assert!(!unsafe { IsWindowEnabled(edit) }.as_bool());
    let area = app.ui.area(&1).unwrap();
    assert!(
        !app.ui
            .mouse_down((area.left + 4.0, area.top + 4.0), Instant::now())
    );
    for _ in 0..2 {
        app.ui.focus_next(false);
        app.run();
        assert_eq!(focus(), app.hwnd);
        assert_eq!(app.ui.press_focused(Instant::now()), Some(3));
    }
    app.fields.set_text(&1, "█");
    assert_eq!(app.fields.text(&1), "█");
    assert_eq!(app.events(), []);

    show(&mut app, true);
    assert_eq!(ink(), 0xC80000);
    assert!(unsafe { IsWindowEnabled(edit) }.as_bool());
}

/// Such as a name that is off while it is saved.
#[test]
fn the_keyboard_comes_back_when_it_is_on_again() {
    let mut app = App::new();
    let edit = app.edits()[0];
    app.click(1);
    for (on, place) in [(false, app.hwnd), (true, edit)] {
        app.ui
            .show(Field::new(1, "Tên").enabled(on), Instant::now());
        app.run();
        assert_eq!(focus(), place);
    }
}

#[test]
fn it_can_have_several_lines() {
    let mut app = App::new();
    let line = {
        let place = app.place(app.edits()[0]);
        place.bottom - place.top
    };
    let one = app.ui.area(&1).unwrap();
    let show = |app: &mut App, lines| {
        let field = Field::new(1, "Ghi chú").lines(lines);
        app.ui.show(Group::column().with(field), Instant::now());
        // once is enough for all of it
        app.fields.update(&mut app.ui).unwrap().apply();
        app.edits()[0]
    };
    app.fields.set_text(&1, "một\nhai");
    app.click(1);
    let edit = show(&mut app, 4);
    // the text and the keyboard stay with it
    assert_eq!(app.fields.text(&1), "một\nhai");
    assert_eq!(focus(), edit);
    assert_eq!(app.events(), []);
    let (area, place) = (app.ui.area(&1).unwrap(), app.place(edit));
    assert_eq!(place.bottom - place.top, 4 * line);
    let grown = (area.bottom - area.top) - (one.bottom - one.top);
    assert!((grown - 3.0 * line as f32).abs() < 3.0, "{grown} {line}");
    assert!(place.top > area.top as i32 + 4 && place.bottom < area.bottom as i32 - 4);

    unsafe { SendMessageW(edit, EM_SETSEL, Some(WPARAM(99)), Some(LPARAM(99))) };
    app.key(edit, VK_RETURN);
    app.write(edit, "ba");
    assert_eq!(app.fields.text(&1), "một\nhai\nba");
    assert_eq!(app.events(), [(1, FieldEvent::Changed)]);
    let mut keys = [0; 256];
    keys[VK_CONTROL.0 as usize] = 0x80;
    unsafe { SetKeyboardState(&keys) }.unwrap();
    app.key(edit, VK_RETURN);
    unsafe { SetKeyboardState(&[0; 256]) }.unwrap();
    app.write(edit, "\n");
    assert_eq!(app.events(), [(1, FieldEvent::Entered)]);
    assert_eq!(app.fields.text(&1), "một\nhai\nba");
    // Long ones wrap.
    app.fields.set_text(&1, &"chữ ".repeat(60));
    let lines = unsafe { SendMessageW(edit, EM_GETLINECOUNT, None, None) }.0;
    assert!(lines > 3, "{lines}");

    app.fields.set_text(&1, "một");
    let edit = show(&mut app, 1);
    assert_eq!((focus(), app.fields.text(&1)), (edit, "một".into()));
}

#[test]
fn the_wheel_scrolls_several_lines() {
    let mut app = App::new();
    app.ui
        .show(Field::new(1, "Ghi chú").lines(3), Instant::now());
    app.run();
    let edit = app.edits()[0];
    app.fields.set_text(&1, "1\n2\n3\n4\n5\n6\n7\n8\n9");
    let wheel = |turned: i32| {
        let turned = WPARAM((turned as usize) << 16 & 0xFFFF_0000);
        unsafe {
            SendMessageW(edit, WM_MOUSEWHEEL, Some(turned), Some(LPARAM(0)));
            SendMessageW(edit, EM_GETFIRSTVISIBLELINE, None, None).0
        }
    };
    let down = wheel(-120);
    assert!((1..=3).contains(&down), "{down}");
    assert_eq!(wheel(120), 0);
    // a touchpad
    assert_eq!([0; 4].map(|_| wheel(-30))[3], down);
    assert_eq!(app.events(), []);
}

const CTRL_A: &str = "\u{1}";
const CTRL_BACKSPACE: &str = "\u{7f}";

#[test]
fn ctrl_a_selects_all() {
    let mut app = App::new();
    let edit = app.edits()[0];
    app.fields.set_text(&1, "một hai");
    app.write(edit, CTRL_A);
    assert_eq!(app.events(), []);
    app.write(edit, "x");
    assert_eq!(app.fields.text(&1), "x");
}

#[test]
fn ctrl_backspace_deletes_a_word() {
    let mut app = App::new();
    app.ui
        .show(Field::new(1, "Ghi chú").lines(3), Instant::now());
    app.run();
    let edit = app.edits()[0];
    let select = |from: usize, to: isize| unsafe {
        SendMessageW(edit, EM_SETSEL, Some(WPARAM(from)), Some(LPARAM(to)));
    };
    for (before, after) in [
        ("một hai ba", "một hai "),
        ("một hai  ", "một "),
        ("một", ""),
        ("", ""),
        ("a.b, tie\u{302}\u{301}ng_1", "a.b, "),
        ("a.b, ", "a.b"),
        ("một\nhai", "một\n"),
        ("một\n  ", "một\n"),
        ("một\n", "một"),
        ("日本 👍", "日本 "),
    ] {
        app.fields.set_text(&1, before);
        select(99, 99);
        app.write(edit, CTRL_BACKSPACE);
        assert_eq!(app.fields.text(&1), after, "{before:?}");
    }
    app.events();
    app.fields.set_text(&1, "một hai ba");
    select(7, 7);
    app.write(edit, CTRL_BACKSPACE);
    assert_eq!(app.fields.text(&1), "một  ba");
    assert_eq!(app.events(), [(1, FieldEvent::Changed)]);
    unsafe { SendMessageW(edit, EM_UNDO, None, None) };
    assert_eq!(app.fields.text(&1), "một hai ba");
    select(2, 5);
    app.write(edit, CTRL_BACKSPACE);
    assert_eq!(app.fields.text(&1), "mộai ba");

    app.ui
        .show(Field::new(1, "Mật khẩu").password(), Instant::now());
    app.run();
    let edit = app.edits()[0];
    unsafe { SendMessageW(edit, EM_SETSEL, Some(WPARAM(99)), Some(LPARAM(99))) };
    app.write(edit, CTRL_BACKSPACE);
    assert_eq!(app.fields.text(&1), "");
}

#[test]
fn a_long_text_can_get_longer() {
    let mut app = App::new();
    for lines in [1, 2] {
        app.ui
            .show(Field::new(1, "Ghi chú").lines(lines), Instant::now());
        app.run();
        app.fields.set_text(&1, &"a".repeat(70_000));
        app.write(app.edits()[0], "x");
        assert_eq!(app.fields.text(&1).len(), 70_001);
    }
}

/// Eight fields of which about four can be seen, below the button 9.
fn many(app: &mut App) {
    let fields = (1..=8).fold(Group::column(), |fields, id| {
        fields.with(Field::new(id, "Ô"))
    });
    let column = Group::column().gap(0.0).with(Button::new(9, "Trên"));
    app.ui.show(column.with(fields.scroll(100)), Instant::now());
    app.run();
}

/// In the window, and only what is seen of it.
fn seen(app: &App, edit: HWND) -> RECT {
    app.place(unsafe { GetParent(edit) }.unwrap())
}

#[test]
fn it_scrolls_with_its_frame() {
    let mut app = App::new();
    many(&mut app);
    let edits = app.edits();
    assert_eq!(edits.len(), 8);
    let mut now = Instant::now();
    for turned in [0, -10, -10, -30, -60, -120, -120, -120, 30, 120] {
        app.ui.mouse_wheel((40.0, 100.0), turned, now);
        now += Duration::from_secs(1);
        app.ui.tick(now);
        app.run();
        let view = (app.ui.area(&9).unwrap().bottom as i32, 200);
        for (id, edit) in (1..).zip(&edits) {
            let (area, all) = (app.ui.area(&id).unwrap(), app.place(*edit));
            let (above, below) = (all.top - area.top as i32, area.bottom as i32 - all.bottom);
            assert!(
                above.abs_diff(below) <= 1 && above > 0,
                "{id}: {above} {below}"
            );
            let seen = seen(&app, *edit);
            let height = (all.bottom.min(view.1) - all.top.max(view.0)).max(0);
            assert_eq!(seen.bottom - seen.top, height, "{id}");
            assert!(height == 0 || seen.top >= view.0 && seen.bottom <= view.1);
        }
    }
}

#[test]
fn it_comes_back_when_the_user_writes() {
    let mut app = App::new();
    many(&mut app);
    let edit = app.edits()[0];
    app.click(1);
    let mut now = Instant::now();
    app.ui.mouse_wheel((40.0, 100.0), -1200, now);
    let mut look = |app: &mut App| {
        for _ in 0..2 {
            now += Duration::from_secs(1);
            app.ui.tick(now);
            app.run();
        }
        let seen = seen(app, edit);
        seen.bottom - seen.top
    };
    assert_eq!(look(&mut app), 0);
    assert_eq!(focus(), edit);
    app.write(edit, "x");
    assert!(look(&mut app) > 10);
    assert_eq!(app.fields.text(&1), "x");
}

#[test]
fn at_its_end_the_wheel_is_for_what_is_around_it() {
    let mut app = App::new();
    app.ui
        .show(Field::new(1, "Ghi chú").lines(2), Instant::now());
    app.run();
    let several = app.edits()[0];
    app.fields.set_text(&1, "1\n2\n3\n4");
    let wheel = |edit: HWND, turned: i32| {
        WHEELS.with(|wheels| wheels.set(0));
        let turned = WPARAM((turned as usize) << 16 & 0xFFFF_0000);
        unsafe { SendMessageW(edit, WM_MOUSEWHEEL, Some(turned), Some(LPARAM(0))) };
        WHEELS.with(Cell::get)
    };
    assert_eq!(
        [120, -120, -120].map(|turned| wheel(several, turned)),
        [1, 0, 1]
    );
    app.ui.show(Field::new(1, "Ghi chú"), Instant::now());
    app.run();
    assert_eq!(wheel(app.edits()[0], 120), 1);
}

#[test]
fn it_keeps_its_font_with_more_lines() {
    let mut app = App::new();
    let font = |edit| unsafe { SendMessageW(edit, WM_GETFONT, None, None) }.0;
    let one = font(app.edits()[0]);
    assert_ne!(one, 0);
    for lines in [4, 1] {
        app.ui
            .show(Field::new(1, "Ghi chú").lines(lines), Instant::now());
        app.run();
        assert_eq!(font(app.edits()[0]), one, "{lines}");
    }
}

/// The documentation of Windows promises dots only for one line.
#[test]
fn a_password_has_one_line() {
    let mut app = App::new();
    let several = |field: Field<u32>| field.password().lines(3);
    let later = |field: Field<u32>| field.lines(3).password();
    let one = app.ui.area(&1).unwrap();
    for change in [several, later] {
        let field = change(Field::new(1, "Mật khẩu"));
        let column = Group::column().padding(20.0).with(field);
        app.ui.show(column, Instant::now());
        app.run();
        let area = app.ui.area(&1).unwrap();
        assert_eq!(area.bottom - area.top, one.bottom - one.top);
    }
}

/// Only the field 1, for a search.
fn search(app: &mut App, enabled: bool) -> HWND {
    let field = Field::new(1, "Tìm").search().enabled(enabled);
    let column = Group::column().padding(20.0).with(field);
    app.ui.show(column, Instant::now());
    app.run();
    app.edits()[0]
}

/// The middle of the × in the field 1.
fn cross(app: &App) -> (f32, f32) {
    let area = app.ui.area(&1).unwrap();
    (area.right - 18.0, (area.top + area.bottom) / 2.0)
}

fn click_at(app: &mut App, down: (f32, f32), up: (f32, f32)) {
    let now = Instant::now();
    app.ui.mouse_moved(Some(down), now);
    assert!(app.ui.mouse_down(down, now));
    app.ui.mouse_moved(Some(up), now);
    assert_eq!(app.ui.mouse_up(up, now), None);
    app.run();
}

#[test]
fn a_click_on_the_cross_deletes_the_text() {
    let mut app = App::new();
    let edit = search(&mut app, true);
    app.write(edit, "Tiếng Việt");
    app.events();
    unsafe { SetFocus(Some(app.hwnd)) }.unwrap();
    app.run();
    let cross = cross(&app);
    click_at(&mut app, cross, cross);
    assert_eq!(app.fields.text(&1), "");
    assert_eq!(app.events(), [(1, FieldEvent::Changed)]);
    // so the user can go on with another word
    assert_eq!(focus(), edit);
    unsafe { SendMessageW(edit, EM_UNDO, None, None) };
    app.run();
    assert_eq!(app.fields.text(&1), "Tiếng Việt");
}

#[test]
fn only_a_whole_click_on_the_cross_counts() {
    let mut app = App::new();
    let edit = search(&mut app, true);
    let cross = cross(&app);
    let beside = (cross.0 - 60.0, cross.1);
    // nothing to delete
    click_at(&mut app, cross, cross);
    assert_eq!(app.events(), []);
    app.write(edit, "ab");
    app.events();
    click_at(&mut app, cross, beside);
    click_at(&mut app, beside, cross);
    assert_eq!(app.fields.text(&1), "ab");
    // the mouse went away while it was down
    app.ui.mouse_down(cross, Instant::now());
    app.ui.mouse_lost(Instant::now());
    app.ui.mouse_up(cross, Instant::now());
    app.run();
    assert_eq!((app.fields.text(&1).as_str(), app.events()), ("ab", vec![]));
}

#[test]
fn a_search_that_is_off_keeps_its_text() {
    let mut app = App::new();
    let edit = search(&mut app, true);
    app.write(edit, "ab");
    search(&mut app, false);
    let cross = cross(&app);
    assert!(!app.ui.mouse_down(cross, Instant::now()));
    app.ui.mouse_up(cross, Instant::now());
    app.run();
    assert_eq!(app.fields.text(&1), "ab");
}

#[test]
fn escape_deletes_a_search_before_the_window_hears_of_it() {
    let mut app = App::new();
    let edit = search(&mut app, true);
    app.write(edit, "ab");
    app.events();
    app.key(edit, VK_ESCAPE);
    assert_eq!(app.fields.text(&1), "");
    assert_eq!(app.events(), [(1, FieldEvent::Changed)]);
    // the key is still down, and the window may close with it
    let (key, again) = (WPARAM(VK_ESCAPE.0.into()), LPARAM(1 | 1 << 30));
    unsafe { PostMessageW(Some(edit), WM_KEYDOWN, key, again) }.unwrap();
    app.run();
    assert_eq!(app.keys, []);
    app.key(edit, VK_ESCAPE);
    assert_eq!(app.keys, [VK_ESCAPE]);
}

#[test]
fn a_search_has_room_for_its_pictures() {
    let mut app = App::new();
    let edit = search(&mut app, true);
    let area = app.ui.area(&1).unwrap();
    let place = app.place(edit);
    let scale = unsafe { GetDpiForWindow(app.hwnd) } as f32 / 96.0;
    assert_eq!(place.left, ((area.left + 37.0) * scale).round() as i32);
    assert_eq!(place.right, ((area.right - 36.0) * scale).round() as i32);
    // the text does not jump when the cross comes
    app.write(edit, "a");
    assert_eq!(app.place(edit), place);
}

#[test]
fn the_cross_is_there_as_long_as_there_is_a_text() {
    let mut app = App::new();
    let edit = search(&mut app, true);
    let surface = Surface::new(96.0).unwrap();
    let at = cross(&app);
    let draw = |app: &mut App| {
        let bitmap = Bitmap::new(300, 200);
        let now = Instant::now() + Duration::from_secs(1);
        let paint = |frame: &Frame| app.ui.draw(frame, now);
        bitmap.draw(&surface, paint).unwrap();
        assert!(!app.ui.needs_frame());
        bitmap.pixels()
    };
    let empty = draw(&mut app);
    app.write(edit, "ab");
    assert!(app.ui.needs_frame());
    let filled = draw(&mut app);
    let changed: Vec<_> = (0..empty.len())
        .filter(|at| empty[*at] != filled[*at])
        .collect();
    assert!(!changed.is_empty());
    for pixel in changed {
        let (x, y) = ((pixel % 300) as f32, (pixel / 300) as f32);
        assert!((x - at.0).abs() < 8.0 && (y - at.1).abs() < 8.0);
    }
    // it lights up under the mouse
    app.ui.mouse_moved(Some(at), Instant::now());
    assert!(app.ui.needs_frame());
    assert!(draw(&mut app) != filled);
    app.fields.set_text(&1, "");
    app.run();
    assert!(app.ui.needs_frame());
    assert!(draw(&mut app) == empty);
    // nobody can use it in a field that is off
    search(&mut app, false);
    let empty = draw(&mut app);
    app.fields.set_text(&1, "ab");
    app.run();
    assert!(draw(&mut app) == empty);
}
