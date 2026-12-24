# Parton

Lightweight Rust building blocks for native Windows apps: UI primitives, app-to-app contracts, and a test harness.

> **Not ready for use.** There is no release yet, and the API can change at any time.

Parton is a toolkit, not a framework. Your app keeps its window, its message loop and its data, and calls only the parts it needs.

## What works today

`Surface` draws opaque windows with Direct2D on the CPU. It does not load a graphics driver, so a small window stays small in memory. It also takes care of what is easy to get wrong:

- a frame is always ended, even when painting fails
- a lost render target is rebuilt and the frame painted again
- a DPI or size that makes no sense is refused

```rust
use parton::Surface;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::core::Result;

const BACKGROUND: D2D1_COLOR_F = D2D1_COLOR_F { r: 0.07, g: 0.07, b: 0.09, a: 1.0 };

/// Call this for `WM_PAINT`.
fn paint(surface: &Surface, hwnd: HWND) -> Result<()> {
    let mut client = RECT::default();
    let mut ps = PAINTSTRUCT::default();
    unsafe {
        GetClientRect(hwnd, &mut client)?;
        let hdc = BeginPaint(hwnd, &mut ps);
        let drawn = surface.draw(hdc.0, client.right as u32, client.bottom as u32, |frame| {
            let target: &ID2D1DCRenderTarget = frame.as_interface();
            target.Clear(Some(&BACKGROUND));
            Ok(())
        });
        let _ = EndPaint(hwnd, &ps);
        drawn
    }
}
```

[examples/window.rs](examples/window.rs) is a complete window with text, resizing and DPI changes:

```sh
cargo run --example window
```

`LayeredSurface` does the same for popups and overlays with see-through parts. Create the window with `WS_EX_LAYERED`. There is no `WM_PAINT` here: call `draw` when something changes, and Windows keeps the frame.

```rust
use parton::LayeredSurface;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{D2D1_ROUNDED_RECT, ID2D1DCRenderTarget};
use windows::core::Result;

const DARK: D2D1_COLOR_F = D2D1_COLOR_F { r: 0.07, g: 0.07, b: 0.09, a: 0.8 };

/// Shows a 200 x 48 bar at the top left of the screen, at 100% scaling.
fn show(surface: &LayeredSurface, hwnd: HWND) -> Result<()> {
    let bar = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F { left: 0.0, top: 0.0, right: 200.0, bottom: 48.0 },
        radiusX: 12.0,
        radiusY: 12.0,
    };
    // position and size in pixels, then the opacity of the whole window
    surface.draw(hwnd.0, (24, 24), (200, 48), 255, |frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        unsafe {
            let brush = target.CreateSolidColorBrush(&DARK, None)?;
            target.FillRoundedRectangle(&bar, &brush);
        }
        Ok(())
    })
}

/// Fades the bar without drawing it again.
fn dim(hwnd: HWND) -> Result<()> {
    LayeredSurface::set_opacity(hwnd.0, 128)
}
```

[examples/overlay.rs](examples/overlay.rs) is a bar that stays on top, never takes the focus, fades, and can be dragged between monitors:

```sh
cargo run --example overlay
```

## Development

Windows only, with Rust 1.85 or newer. CI runs these on every pull request, and the tests on 32-bit Windows too:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo doc --no-deps --locked
cargo test --locked
```

The tests compare the pixels of memory bitmaps and use hidden windows, so nothing shows up on the screen and no GPU is needed. One more test does read the screen. Run it by hand on an unlocked desktop:

```sh
cargo test --test layered -- --ignored
```

## License

[MIT](LICENSE)
