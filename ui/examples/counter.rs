//! The smallest window with controls: a button that counts.
//!
//! Run it with `cargo run -p parton-ui --example counter`. docs/first-window.md goes through it.

#![windows_subsystem = "windows"]

use std::cell::RefCell;
use std::rc::Rc;

use parton_ui::{Button, Event, Group, Host, Label};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, IDC_ARROW, LoadCursorW, PostQuitMessage,
    RegisterClassW, SW_SHOWDEFAULT, ShowWindow, WINDOW_EX_STYLE, WM_DESTROY, WNDCLASSW,
    WS_OVERLAPPEDWINDOW,
};
use windows::core::{Result, w};

#[derive(Clone, PartialEq)]
enum Id {
    Less,
    More,
}

thread_local! {
    static HOST: RefCell<Option<Rc<Host<Id>>>> = const { RefCell::new(None) };
}

fn main() -> Result<()> {
    let hwnd = window()?;
    let host = Rc::new(Host::new(hwnd.0)?);
    HOST.set(Some(host.clone()));

    let mut count = 0;
    host.show(|_| content(count));
    let _ = unsafe { ShowWindow(hwnd, SW_SHOWDEFAULT) };
    while let Some(event) = host.next_event()? {
        match event {
            Event::Clicked(Id::Less) => count -= 1,
            Event::Clicked(Id::More) => count += 1,
            _ => {}
        }
        host.show(|_| content(count));
    }
    Ok(())
}

fn content(count: i32) -> Group<Id> {
    Group::row()
        .padding(24.0)
        .gap(12.0)
        .with(Label::new(format!("Count: {count}")).fill())
        .with(Button::new(Id::Less, "Less").enabled(count > 0))
        .with(Button::new(Id::More, "More").main())
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let host = HOST.with_borrow(Clone::clone);
    if let Some(answer) = host.and_then(|host| unsafe { host.message(msg, w.0, l.0) }) {
        return LRESULT(answer);
    }
    if msg == WM_DESTROY {
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

fn window() -> Result<HWND> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("PartonCounterExample"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let scale = GetDpiForSystem() as f32 / 96.0;
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            w!("Counter"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            (420.0 * scale) as i32,
            (160.0 * scale) as i32,
            None,
            None,
            Some(instance),
            None,
        )
    }
}
