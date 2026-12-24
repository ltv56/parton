//! Draws on hidden windows. Windows gives no way to read a layered window back, so the pixels are
//! checked by the unit tests in `src/layered.rs`.

use std::ffi::c_void;
use std::ptr::null_mut;

use parton::{Frame, LayeredSurface};
use windows::Win32::Foundation::{COLORREF, E_FAIL, E_INVALIDARG, HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetWindowRect, LWA_ALPHA, SetLayeredWindowAttributes,
    WINDOW_EX_STYLE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{Error, Result, w};

/// A window that is never shown.
struct Window(HWND);

impl Window {
    fn layered() -> Self {
        Self::new(WS_EX_LAYERED)
    }

    fn new(style: WINDOW_EX_STYLE) -> Self {
        unsafe {
            // real pixels, also on a scaled monitor
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let hwnd = CreateWindowExW(
                style | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("Static"),
                w!(""),
                WS_POPUP,
                10,
                20,
                30,
                40,
                None,
                None,
                None,
                None,
            );
            Self(hwnd.unwrap())
        }
    }

    fn raw(&self) -> *mut c_void {
        self.0.0
    }

    /// Left, top, width and height.
    fn place(&self) -> [i32; 4] {
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.0, &mut r).unwrap() };
        [r.left, r.top, r.right - r.left, r.bottom - r.top]
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn half_white(frame: &Frame) -> Result<()> {
    let target: &ID2D1DCRenderTarget = frame.as_interface();
    let color = D2D1_COLOR_F {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 0.5,
    };
    unsafe { target.Clear(Some(&color)) };
    Ok(())
}

fn must_not_paint(_: &Frame) -> Result<()> {
    panic!("must not paint")
}

#[test]
fn the_window_takes_the_position_and_size_of_the_frame() {
    let (surface, window) = (LayeredSurface::new(96.0).unwrap(), Window::layered());
    // left of and above the main monitor
    for (position, size) in [((100, 200), (300, 50)), ((-700, -80), (64, 128))] {
        let drawn = surface.draw(window.raw(), position, size, 255, |frame| {
            half_white(frame)?;
            Ok("drawn")
        });
        assert_eq!(drawn, Ok("drawn"));
        let want = [position.0, position.1, size.0 as i32, size.1 as i32];
        assert_eq!(window.place(), want);
    }
}

#[test]
fn a_failed_frame_leaves_the_window_alone() {
    let (surface, window) = (LayeredSurface::new(96.0).unwrap(), Window::layered());
    surface
        .draw(window.raw(), (100, 200), (300, 50), 255, half_white)
        .unwrap();
    let failed: Result<()> = surface.draw(window.raw(), (0, 0), (10, 10), 255, |_| {
        Err(Error::from(E_FAIL))
    });
    assert_eq!(failed.unwrap_err().code(), E_FAIL);
    assert_eq!(window.place(), [100, 200, 300, 50]);

    surface
        .draw(window.raw(), (1, 2), (3, 4), 255, half_white)
        .unwrap();
    assert_eq!(window.place(), [1, 2, 3, 4]);
}

#[test]
fn a_size_that_makes_no_sense_is_refused() {
    let (surface, window) = (LayeredSurface::new(96.0).unwrap(), Window::layered());
    for size in [(0, 10), (10, 0), (u32::MAX, 10), (10, u32::MAX)] {
        let refused = surface.draw(window.raw(), (0, 0), size, 255, must_not_paint);
        assert_eq!(refused.unwrap_err().code(), E_INVALIDARG, "{size:?}");
    }
    assert_eq!(window.place(), [10, 20, 30, 40]);
}

#[test]
fn a_size_too_big_for_memory_is_an_error() {
    let (surface, window) = (LayeredSurface::new(96.0).unwrap(), Window::layered());
    let size = (i32::MAX as u32, i32::MAX as u32);
    let failed = surface.draw(window.raw(), (0, 0), size, 255, must_not_paint);
    assert!(failed.unwrap_err().code().is_err());
}

#[test]
fn a_window_that_cannot_show_the_frame_is_an_error() {
    let surface = LayeredSurface::new(96.0).unwrap();
    let ordinary = Window::new(WINDOW_EX_STYLE::default());
    let gone = {
        let window = Window::layered();
        window.raw()
    };
    let constant_alpha = Window::layered();
    unsafe { SetLayeredWindowAttributes(constant_alpha.0, COLORREF(0), 128, LWA_ALPHA).unwrap() };

    for (name, hwnd) in [
        ("no window", null_mut()),
        ("ordinary", ordinary.raw()),
        ("gone", gone),
        ("constant alpha", constant_alpha.raw()),
    ] {
        let failed = surface.draw(hwnd, (0, 0), (10, 10), 255, half_white);
        let code = failed.expect_err(name).code();
        assert!(code.is_err(), "{name}: {code:?}");

        let code = LayeredSurface::set_opacity(hwnd, 128)
            .expect_err(name)
            .code();
        assert!(code.is_err(), "{name}: {code:?}");
    }
}

#[test]
fn fading_keeps_the_place_of_the_window() {
    let (surface, window) = (LayeredSurface::new(96.0).unwrap(), Window::layered());
    surface
        .draw(window.raw(), (100, 200), (300, 50), 0, half_white)
        .unwrap();
    for opacity in [1, 128, 255, 0] {
        assert_eq!(LayeredSurface::set_opacity(window.raw(), opacity), Ok(()));
        assert_eq!(window.place(), [100, 200, 300, 50]);
    }
}

#[test]
fn a_dpi_that_makes_no_sense_is_refused() {
    for dpi in [0.0, -96.0, f32::NAN, f32::INFINITY] {
        let refused = LayeredSurface::new(dpi).err().map(|e| e.code());
        assert_eq!(refused, Some(E_INVALIDARG), "{dpi}");
        let refused = LayeredSurface::new(96.0).unwrap().set_dpi(dpi);
        assert_eq!(refused.unwrap_err().code(), E_INVALIDARG, "{dpi}");
    }
}
