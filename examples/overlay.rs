//! A see-through bar on top of everything, drawn with `LayeredSurface`. It never takes the focus.
//!
//! Run it with `cargo run --example overlay`. Drag the bar to move it, right-click it to close it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use parton::{Frame, LayeredSurface, Motion, animations_enabled};
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ROUNDED_RECT, ID2D1DCRenderTarget,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, GetWindowRect,
    IDC_ARROW, KillTimer, LoadCursorW, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetTimer, SetWindowPos,
    ShowWindow, WM_APP, WM_CAPTURECHANGED, WM_DESTROY, WM_DPICHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{Error, Result, w};
use windows_text::{TextFormat, TextLayout};

const BAR: D2D1_COLOR_F = rgba(0x12, 0x13, 0x16, 0.8);
const TEXT: D2D1_COLOR_F = rgba(0xE6, 0xE4, 0xDE, 1.0);

// In units of 1/96 inch.
const MARGIN: f32 = 24.0;
const PADDING: f32 = 16.0;
const RADIUS: f32 = 12.0;
const MAX_TEXT_WIDTH: f32 = 420.0;

const NEXT_LINE: usize = 1;
const LINE_MS: u32 = 3000;
const FADE: usize = 2;
const FRAME_MS: u32 = 16;
const FADE_IN: Duration = Duration::from_millis(250);
const FADE_DRAG: Duration = Duration::from_millis(400);
const DRAGGED: f32 = 0.6;
const REDRAW: u32 = WM_APP;

const LINES: [&str; 4] = [
    "Drawn on the CPU, with see-through corners.",
    "Những hàng cây ở phố cũ.",
    "今天天气很好，我们去公园走走吧。",
    "A longer line makes the bar grow to the left, and a line that is too long for it wraps.",
];

/// What stays in place when the next frame has another size.
enum Keep {
    /// The bottom right corner.
    Corner,
    /// Used when the DPI changes, see `LayeredSurface::set_dpi`.
    Centre,
}

struct App {
    surface: LayeredSurface,
    /// Laying out text panics when DirectWrite fails, which ends the example.
    text: TextFormat,
    line: Cell<usize>,
    /// From 0 to 1.
    opacity: Cell<Motion>,
    /// Where the bar was grabbed, while it is dragged. No new frame until it is dropped: another
    /// size would move this spot away from the mouse.
    grab: Cell<Option<(i32, i32)>>,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

impl App {
    fn new(dpi: f32) -> Result<Self> {
        Ok(Self {
            surface: LayeredSurface::new(dpi)?,
            // for the Chinese line, the other languages look the same
            text: TextFormat::new("Segoe UI", 18.0).with_locale("zh-CN"),
            line: Cell::new(0),
            opacity: Cell::new(fade_in()),
            grab: Cell::new(None),
        })
    }

    fn next_line(&self) {
        self.line.set((self.line.get() + 1) % LINES.len());
        self.opacity.set(fade_in());
    }

    fn opacity(&self, now: Instant) -> u8 {
        (255.0 * self.opacity.get().value(now)).round() as u8
    }

    /// Draws the current line on a bar that fits it.
    fn show(&self, hwnd: HWND, keep: Keep) -> Result<()> {
        let line = LINES[self.line.get()];
        let layout = TextLayout::new(line, &self.text, MAX_TEXT_WIDTH, f32::MAX);
        let text = layout.metrics();
        let (width, height) = (text.width + 2.0 * PADDING, text.height + 2.0 * PADDING);

        let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
        let size = (
            (width * scale).ceil() as i32,
            (height * scale).ceil() as i32,
        );
        let position = position(hwnd, size, (MARGIN * scale) as i32, keep)?;
        self.surface.draw(
            hwnd.0,
            position,
            (size.0 as u32, size.1 as u32),
            self.opacity(Instant::now()),
            |frame| draw(frame, &layout, width, height),
        )
    }
}

/// No time at all when the user turned animations off.
fn unless_disabled(duration: Duration) -> Duration {
    if animations_enabled() {
        duration
    } else {
        Duration::ZERO
    }
}

fn fade_in() -> Motion {
    let mut opacity = Motion::new(0.0);
    opacity.ease_to(1.0, unless_disabled(FADE_IN), Instant::now());
    opacity
}

fn draw(frame: &Frame, layout: &TextLayout, width: f32, height: f32) -> Result<()> {
    let target: &ID2D1DCRenderTarget = frame.as_interface();
    let bar = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: width,
            bottom: height,
        },
        radiusX: RADIUS,
        radiusY: RADIUS,
    };
    unsafe {
        let brush = target.CreateSolidColorBrush(&BAR, None)?;
        target.FillRoundedRectangle(&bar, &brush);
        brush.SetColor(&TEXT);
        target.DrawTextLayout(
            Vector2::new(PADDING, PADDING),
            layout.as_interface::<IDWriteTextLayout>(),
            &brush,
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
        );
    }
    Ok(())
}

/// Where a bar of this size goes. The first one goes to the bottom right of the monitor.
fn position(
    hwnd: HWND,
    (width, height): (i32, i32),
    margin: i32,
    keep: Keep,
) -> Result<(i32, i32)> {
    let mut bar = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut bar)? };
    if bar.right > bar.left {
        return Ok(match keep {
            Keep::Corner => (bar.right - width, bar.bottom - height),
            Keep::Centre => (
                (bar.left + bar.right - width) / 2,
                (bar.top + bar.bottom - height) / 2,
            ),
        });
    }
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info).ok()?;
    }
    Ok((
        info.rcWork.right - margin - width,
        info.rcWork.bottom - margin - height,
    ))
}

/// A clone, so nothing is borrowed while Windows calls back into `wnd_proc`.
fn app() -> Option<Rc<App>> {
    APP.with_borrow(Clone::clone)
}

/// Returns whether the new frame is on the screen.
fn show(hwnd: HWND, keep: Keep) -> bool {
    match app().map(|app| app.show(hwnd, keep)) {
        Some(Ok(())) => true,
        Some(Err(e)) => {
            eprintln!("drawing failed: {e}");
            false
        }
        None => false,
    }
}

fn start_timer(hwnd: HWND, id: usize, ms: u32) {
    if unsafe { SetTimer(Some(hwnd), id, ms, None) } == 0 {
        eprintln!("timer {id} failed: {}", Error::from_thread());
    }
}

/// The bar is fainter while it is dragged. Grabbing or dropping it can come in the middle of a fade.
fn fade_to(hwnd: HWND, app: &App, target: f32) {
    let mut opacity = app.opacity.get();
    opacity.spring_to(target, unless_disabled(FADE_DRAG), Instant::now());
    app.opacity.set(opacity);
    start_timer(hwnd, FADE, FRAME_MS);
}

fn drag(hwnd: HWND, grab: (i32, i32), mouse: (i32, i32)) {
    let mut bar = RECT::default();
    unsafe {
        if GetWindowRect(hwnd, &mut bar).is_ok() {
            let _ = SetWindowPos(
                hwnd,
                None,
                bar.left + mouse.0 - grab.0,
                bar.top + mouse.1 - grab.1,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

/// The mouse position in the window. It is negative left of it or above it.
fn mouse(lparam: LPARAM) -> (i32, i32) {
    let part = |bits: isize| i32::from(bits as i16);
    (part(lparam.0), part(lparam.0 >> 16))
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER if wparam.0 == NEXT_LINE => {
            if let Some(app) = app().filter(|app| app.grab.get().is_none()) {
                app.next_line();
                // after a failed draw the old line is still there, and must not fade again
                if show(hwnd, Keep::Corner) {
                    start_timer(hwnd, FADE, FRAME_MS);
                }
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == FADE => {
            if let Some(app) = app() {
                let now = Instant::now();
                if let Err(e) = LayeredSurface::set_opacity(hwnd.0, app.opacity(now)) {
                    eprintln!("fading failed: {e}");
                }
                if !app.opacity.get().is_moving(now) {
                    let _ = unsafe { KillTimer(Some(hwnd), FADE) };
                }
            }
            LRESULT(0)
        }
        REDRAW => {
            if app().is_some_and(|app| app.grab.get().is_none()) {
                show(hwnd, Keep::Centre);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let dpi = (wparam.0 & 0xFFFF) as f32;
            if let Some(Err(e)) = app().map(|app| app.surface.set_dpi(dpi)) {
                eprintln!("DPI change failed: {e}");
            }
            // It can come in the middle of a frame, so draw later.
            let _ = unsafe { PostMessageW(Some(hwnd), REDRAW, WPARAM(0), LPARAM(0)) };
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let Some(app) = app() {
                app.grab.set(Some(mouse(lparam)));
                unsafe { SetCapture(hwnd) };
                fade_to(hwnd, &app, DRAGGED);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(grab) = app().and_then(|app| app.grab.get()) {
                drag(hwnd, grab, mouse(lparam));
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            LRESULT(0)
        }
        // also when another window takes the mouse away
        WM_CAPTURECHANGED => {
            if let Some(app) = app() {
                app.grab.set(None);
                fade_to(hwnd, &app, 1.0);
            }
            // the DPI may have changed on the way
            let _ = unsafe { PostMessageW(Some(hwnd), REDRAW, WPARAM(0), LPARAM(0)) };
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let _ = unsafe { DestroyWindow(hwnd) };
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn main() -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("PartonOverlayExample"),
            ..Default::default()
        };
        RegisterClassW(&class);

        // The first frame sets the position and size.
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.lpszClassName,
            w!("Parton overlay"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        APP.set(Some(Rc::new(App::new(GetDpiForWindow(hwnd) as f32)?)));
        show(hwnd, Keep::Corner);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        start_timer(hwnd, FADE, FRAME_MS);
        start_timer(hwnd, NEXT_LINE, LINE_MS);

        let mut msg = MSG::default();
        // 0 is WM_QUIT and -1 an error, which as_bool() would take for a message
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
