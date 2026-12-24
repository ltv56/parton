//! An ordinary window that draws itself with `Surface`.
//!
//! Run it with `cargo run --example window`.

use std::cell::RefCell;

use parton::{Frame, Surface};
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ROUNDED_RECT, ID2D1DCRenderTarget,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, HDC, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetDpiForWindow,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DispatchMessageW,
    GetClientRect, GetMessageW, IDC_ARROW, IsZoomed, LoadCursorW, MSG, PostQuitMessage,
    RegisterClassW, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow,
    TranslateMessage, WINDOW_EX_STYLE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_PAINT,
    WNDCLASSW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{Result, w};
use windows_text::{TextFormat, TextLayout};

const BACKGROUND: D2D1_COLOR_F = rgb(0x12, 0x13, 0x16);
const CARD: D2D1_COLOR_F = rgb(0x20, 0x22, 0x27);
const TEXT: D2D1_COLOR_F = rgb(0xE6, 0xE4, 0xDE);

const LINES: [&str; 4] = [
    "Drawn on the CPU, without a graphics driver.",
    "Thử chữ tiếng Việt: những hàng cây ở phố cũ.",
    "试试中文：今天天气很好。",
    "This line wraps when the window gets narrow. Try it.",
];

struct App {
    surface: Surface,
    /// Laying out text panics when DirectWrite fails, which ends the example.
    text: TextFormat,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

const fn rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

impl App {
    fn new(dpi: f32) -> Result<Self> {
        Ok(Self {
            surface: Surface::new(dpi)?,
            // for the Chinese line, the other languages look the same
            text: TextFormat::new("Segoe UI", 15.0).with_locale("zh-CN"),
        })
    }

    fn paint(&self, hwnd: HWND, hdc: HDC) -> Result<()> {
        let mut client = RECT::default();
        unsafe { GetClientRect(hwnd, &mut client)? };
        let (width, height) = (client.right as u32, client.bottom as u32);
        self.surface
            .draw(hdc.0, width, height, |frame| self.draw(frame))
    }

    fn draw(&self, frame: &Frame) -> Result<()> {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        unsafe {
            let width = target.GetSize().width;
            target.Clear(Some(&BACKGROUND));
            let brush = target.CreateSolidColorBrush(&CARD, None)?;
            for (i, line) in LINES.iter().enumerate() {
                let top = 16.0 + i as f32 * 76.0;
                let card = D2D_RECT_F {
                    left: 16.0,
                    top,
                    right: (width - 16.0).max(16.0),
                    bottom: top + 64.0,
                };
                brush.SetColor(&CARD);
                target.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: card,
                        radiusX: 10.0,
                        radiusY: 10.0,
                    },
                    &brush,
                );
                brush.SetColor(&TEXT);
                let room = (card.right - card.left - 28.0).max(0.0);
                let layout = TextLayout::new(line, &self.text, room, 54.0);
                target.DrawTextLayout(
                    Vector2::new(card.left + 14.0, card.top + 10.0),
                    layout.as_interface::<IDWriteTextLayout>(),
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                );
            }
        }
        Ok(())
    }
}

fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    APP.with_borrow(|app| {
        if let Some(Err(e)) = app.as_ref().map(|app| app.paint(hwnd, hdc)) {
            eprintln!("paint failed: {e}");
        }
    });
    let _ = unsafe { EndPaint(hwnd, &ps) };
}

fn dpi_changed(hwnd: HWND, dpi: f32, suggested: RECT) {
    // The borrow ends here: SetWindowPos calls back into wnd_proc.
    let changed = APP.with_borrow(|app| app.as_ref().map(|app| app.surface.set_dpi(dpi)));
    if let Some(Err(e)) = changed {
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
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let dpi = (wparam.0 & 0xFFFF) as f32;
            let suggested = unsafe { *(lparam.0 as *const RECT) };
            dpi_changed(hwnd, dpi, suggested);
            LRESULT(0)
        }
        // every frame covers the whole window
        WM_ERASEBKGND => LRESULT(1),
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
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("PartonWindowExample"),
            ..Default::default()
        };
        RegisterClassW(&class);

        let scale = GetDpiForSystem() as f32 / 96.0;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            w!("Parton window"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            (460.0 * scale) as i32,
            (380.0 * scale) as i32,
            None,
            None,
            Some(instance),
            None,
        )?;
        APP.set(Some(App::new(GetDpiForWindow(hwnd) as f32)?));
        let _ = ShowWindow(hwnd, SW_SHOW);

        let mut msg = MSG::default();
        // 0 is WM_QUIT and -1 an error, which as_bool() would take for a message
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
