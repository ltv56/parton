//! A see-through bar on top of everything, drawn with `LayeredSurface`. It never takes the focus.
//!
//! Run it with `cargo run --example overlay`. Right-click the bar to close it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use parton::{Frame, LayeredSurface};
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ROUNDED_RECT, ID2D1DCRenderTarget,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_METRICS, DWriteCreateFactory, IDWriteFactory,
    IDWriteTextFormat, IDWriteTextLayout,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, IDC_ARROW,
    LoadCursorW, MSG, PostQuitMessage, RegisterClassW, SW_SHOWNOACTIVATE, SetTimer, ShowWindow,
    WM_DESTROY, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{Result, w};

const BAR: D2D1_COLOR_F = rgba(0x12, 0x13, 0x16, 0.8);
const TEXT: D2D1_COLOR_F = rgba(0xE6, 0xE4, 0xDE, 1.0);

// In units of 1/96 inch.
const MARGIN: f32 = 24.0;
const PADDING: f32 = 16.0;
const RADIUS: f32 = 12.0;
const MAX_TEXT_WIDTH: f32 = 420.0;

const NEXT_LINE: usize = 1;
const LINE_MS: u32 = 3000;

const LINES: [&str; 4] = [
    "Drawn on the CPU, with see-through corners.",
    "Những hàng cây ở phố cũ.",
    "今天天气很好，我们去公园走走吧。",
    "A longer line makes the bar grow to the left, and a line that is too long for it wraps.",
];

struct App {
    surface: LayeredSurface,
    dwrite: IDWriteFactory,
    text: IDWriteTextFormat,
    line: Cell<usize>,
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
        let (dwrite, text) = unsafe {
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let text = dwrite.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                18.0,
                w!(""),
            )?;
            (dwrite, text)
        };
        Ok(Self {
            surface: LayeredSurface::new(dpi)?,
            dwrite,
            text,
            line: Cell::new(0),
        })
    }

    /// Draws the current line on a bar that fits it.
    fn show(&self, hwnd: HWND) -> Result<()> {
        let line: Vec<u16> = LINES[self.line.get()].encode_utf16().collect();
        let mut text = DWRITE_TEXT_METRICS::default();
        let layout = unsafe {
            let layout =
                self.dwrite
                    .CreateTextLayout(&line, &self.text, MAX_TEXT_WIDTH, f32::MAX)?;
            layout.GetMetrics(&mut text)?;
            layout
        };
        let (width, height) = (text.width + 2.0 * PADDING, text.height + 2.0 * PADDING);

        let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
        let size = ((width * scale).ceil(), (height * scale).ceil());
        let (right, bottom) = corner(hwnd, (MARGIN * scale) as i32)?;
        self.surface.draw(
            hwnd.0,
            (right - size.0 as i32, bottom - size.1 as i32),
            (size.0 as u32, size.1 as u32),
            |frame| draw(frame, &layout, width, height),
        )
    }
}

fn draw(frame: &Frame, layout: &IDWriteTextLayout, width: f32, height: f32) -> Result<()> {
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
            layout,
            &brush,
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
        );
    }
    Ok(())
}

/// Where the bottom right corner of the bar goes.
fn corner(hwnd: HWND, margin: i32) -> Result<(i32, i32)> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info).ok()?;
    }
    Ok((info.rcWork.right - margin, info.rcWork.bottom - margin))
}

/// A clone, so nothing is borrowed while Windows calls back into `wnd_proc`.
fn app() -> Option<Rc<App>> {
    APP.with_borrow(Clone::clone)
}

fn show(hwnd: HWND) {
    if let Some(Err(e)) = app().map(|app| app.show(hwnd)) {
        eprintln!("drawing failed: {e}");
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER if wparam.0 == NEXT_LINE => {
            if let Some(app) = app() {
                app.line.set((app.line.get() + 1) % LINES.len());
            }
            show(hwnd);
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
        show(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(Some(hwnd), NEXT_LINE, LINE_MS, None);

        let mut msg = MSG::default();
        // 0 is WM_QUIT and -1 an error, which as_bool() would take for a message
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
    // Left to the thread local, the surface would be dropped too late and crash the exit.
    APP.set(None);
    Ok(())
}
