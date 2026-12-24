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

## Development

Windows only. CI runs these on every pull request:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

The tests draw into a memory bitmap and compare pixels, so they need no window and no GPU.

## License

[MIT](LICENSE)
