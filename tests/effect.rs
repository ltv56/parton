//! What needs a real desktop: `cargo test --test effect -- --ignored`. The pixels of a frame are checked
//! by the unit tests in `src/effect.rs`.

use parton::{EffectFrame, EffectSurface};
use windows::Win32::Foundation::{COLORREF, E_FAIL, HWND};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER,
    SetWindowPos, ShowWindow, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{Result, w};

struct Window(HWND);

impl Window {
    /// At 60, 60 on the screen.
    fn shown(size: i32) -> Self {
        let style = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        unsafe {
            let hwnd = CreateWindowExW(
                style,
                w!("Static"),
                w!(""),
                WS_POPUP,
                60,
                60,
                size,
                size,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Self(hwnd)
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// Leaves the whole frame transparent.
const NOTHING: &str = "float soft(float2 p, uint shapes) { return 0; }
    float4 effect(float2 p, uint shapes, float layer) { return 0; }";

fn nothing() -> Vec<u8> {
    parton_shader::compile(NOTHING, "test").unwrap()
}

fn grey(frame: &EffectFrame, level: f32, alpha: f32) -> Result<()> {
    let color = D2D1_COLOR_F {
        r: level,
        g: level,
        b: level,
        a: alpha,
    };
    let context: &ID2D1DeviceContext = frame.as_interface();
    unsafe { context.Clear(Some(&color)) };
    Ok(())
}

/// The red part of a pixel, from 0 to 255.
fn on_screen(x: i32, y: i32) -> i32 {
    unsafe {
        // the first flush may wait for a frame that started before the change
        DwmFlush().unwrap();
        DwmFlush().unwrap();
        let screen = GetDC(None);
        let COLORREF(color) = GetPixel(screen, x, y);
        ReleaseDC(None, screen);
        (color & 0xFF) as i32
    }
}

fn assert_near(seen: i32, want: i32) {
    assert!((seen - want).abs() <= 2, "{seen}, want {want}");
}

#[test]
fn the_effect_in_the_readme_compiles() {
    let readme = include_str!("../README.md");
    let (_, rest) = readme.split_once("```hlsl\n").unwrap();
    let (source, _) = rest.split_once("```").unwrap();
    parton_shader::compile(source, "README.md").unwrap();
}

#[test]
#[ignore = "shows two small windows for a moment and reads the screen"]
fn frames_reach_the_screen() {
    let (below, above) = (Window::shown(80), Window::shown(80));
    let black = EffectSurface::new(below.0.0, 96.0, &nothing()).unwrap();
    black
        .draw((80, 80), &[], &[], |frame| grey(frame, 0.0, 1.0))
        .unwrap();
    let surface = EffectSurface::new(above.0.0, 96.0, &nothing()).unwrap();
    for (level, alpha, want) in [(1.0, 0.5, 128), (1.0, 1.0, 255), (0.25, 1.0, 64)] {
        surface
            .draw((80, 80), &[], &[], |frame| grey(frame, level, alpha))
            .unwrap();
        assert_near(on_screen(100, 100), want);
    }

    // a failed frame leaves the last one, also when it had another size
    for size in [80, 40] {
        let failed = surface.draw((size, size), &[], &[], |frame| {
            grey(frame, 1.0, 1.0)?;
            Err::<(), _>(E_FAIL.into())
        });
        assert!(failed.is_err());
        assert_near(on_screen(70, 70), 64);
        assert_near(on_screen(130, 130), 64);
    }

    // the same when the pictures have to be made again
    let nothing = |_: &EffectFrame| Ok(());
    assert!(surface.draw((u32::MAX, 10), &[], &[], nothing).is_err());
    let failed = surface.draw((80, 80), &[], &[], |_| Err::<(), _>(E_FAIL.into()));
    assert!(failed.is_err());
    assert_near(on_screen(100, 100), 64);

    // a smaller frame leaves the rest of the window see-through
    surface
        .draw((40, 40), &[], &[], |frame| grey(frame, 1.0, 1.0))
        .unwrap();
    assert_near(on_screen(70, 70), 255);
    assert_near(on_screen(130, 130), 0);
    // and a bigger one shows only what fits
    surface
        .draw((200, 200), &[], &[], |frame| grey(frame, 0.5, 1.0))
        .unwrap();
    assert_near(on_screen(130, 130), 128);

    let keep = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
    unsafe { SetWindowPos(above.0, None, 0, 0, 120, 120, keep).unwrap() };
    assert_near(on_screen(170, 170), 128);

    // without its surface the window has no picture
    drop(surface);
    assert_near(on_screen(100, 100), 0);
}
