# Parton

Lightweight Rust building blocks for native Windows apps: controls, windows and effects that you draw yourself, and things that move.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/controls-dark.png">
  <img src="docs/controls-light.png" alt="Two windows made with parton-ui: settings with a text field, a menu, switches and a slider, and a list of tasks">
</picture>

> **Not ready for use.** There is no release yet, and the API can change at any time.

Parton is a toolkit, not a framework. Your app keeps its window, its message loop and its data, and calls only the parts it needs.

## What is not there yet

- More controls. So far the crate `parton-ui` has buttons, icons, switches, checkboxes, pickers, sliders, progress lines, text fields, labels, pictures, long lists and menus, in rows and columns, on cards, and in parts that scroll. The rest you draw yourself with Direct2D.
- Accessibility for what you draw yourself. A screen reader finds nothing in it. It does find the controls of `parton-ui`.
- Parts for apps that talk to each other, and tools to test an app from the outside. Both are planned.

It is tested on Windows 11 and on the Windows Server of GitHub Actions. Nobody has tried it on Windows 10 yet.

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

### Effects

`EffectSurface` is for a window with shapes that melt together, soft shadows and glows, which moves or changes all the time. The effect is a pixel shader of your own, and the CPU runs it. A graphics driver would take about 50 MB and a quarter of a second to start. Create the window with `WS_EX_NOREDIRECTIONBITMAP`. For a picture that grows, `set_place` puts the next frame somewhere else in the window, and both show at the same moment.

You tell Parton where each shape can be seen, and it runs the shader only there, and only for the shapes that are near. Shadows have no edges, so they run for one point in 2x2 pixels or fewer.

This suits small windows: 440 x 300 at 200% scaling with a dozen shapes takes about 4 ms for a frame and one CPU core while it moves, on a desktop computer with 16 threads. It takes nothing while it stands still. For effects that fill the screen, or that never stop, use the graphics card instead.

```hlsl
// src/glow.hlsl
cbuffer App : register(b1) { float4 Colour; float4 Circle[8]; };

float soft(float2 p, uint shapes) { return 0; }

float4 effect(float2 p, uint shapes, float layer) {
    float cover = 0;
    EACH_SHAPE(i, shapes) {
        cover = max(cover, .5 - (distance(p, Circle[i].xy) - Circle[i].z) / FramePixel);
    }
    return Colour * saturate(cover);
}
```

The `parton-shader` crate compiles it in `build.rs`, so your app does not need the compiler. Its documentation has all that a shader can use.

```rust,ignore
fn main() {
    parton_shader::build("src/glow.hlsl");
}
```

```rust
use parton::{EffectSurface, Shape};
use windows::core::Result;

/// `glow` is `include_bytes!(concat!(env!("OUT_DIR"), "/glow.effect"))`.
fn show(hwnd: *mut std::ffi::c_void, dpi: f32, glow: &[u8]) -> Result<EffectSurface> {
    let surface = EffectSurface::new(hwnd, dpi, glow)?;
    let (x, y, radius) = (60.0, 40.0, 24.0);
    let params = [[0.2, 0.5, 1.0, 1.0], [x, y, radius, 0.0]];
    let circle = Shape { left: x, right: x, top: y, bottom: y, reach: radius, soft_reach: None };
    // the last part draws text and icons over the effect with Direct2D
    surface.draw((240, 160), &params, &[circle], |_frame| Ok(()))?;
    Ok(surface)
}
```

`FrameTimer` tells when to draw the next frame while something moves. It is a handle to wait for next to your messages, so there is no thread, and nothing runs when all stands still.

A test of your app can check a frame without a window on the screen. Inside the last part of `draw`, copy the picture that `GetTarget` gives and read the pixels. Call `Flush` first, or the copy has the effect but not your text. The test in [the effect example](examples/effect/src/main.rs) does this.

[examples/effect](examples/effect) is a bar with drops that melt into it. Its shadow and its drops let the mouse through:

```sh
cargo run --release -p effect-example
```

### Motion

`Motion` moves a number to a target over time: an opacity, a position, a size. It has no timer and draws nothing. Ask it for the value of each frame, and stop the timer when it no longer moves.

```rust
use parton::{LayeredSurface, Motion};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::core::Result;

/// Starts to fade a bar in or out. It can come in the middle of another fade.
fn fade(opacity: &mut Motion, target: f32) {
    opacity.spring_to(target, Duration::from_millis(250), Instant::now());
}

/// Call this for the timer. Returns whether the timer is still needed.
fn next_frame(opacity: &Motion, hwnd: HWND) -> Result<bool> {
    let now = Instant::now();
    LayeredSurface::set_opacity(hwnd.0, (255.0 * opacity.value(now)).round() as u8)?;
    Ok(opacity.is_moving(now))
}
```

`ease_to` starts at full speed and slows down, which suits something that appears. `spring_to` starts from the speed it already has, which suits a target that can change halfway, such as the hover of a button.

`swing_to` takes a spring of your own, which can swing past the target, and `kick` pushes a number away from where it is:

```rust
use parton::{Motion, Spring};
use std::time::Instant;

/// Less damping swings longer.
const LOOSE: Spring = Spring { stiffness: 430.0, damping: 8.5 };

fn drop_file(size: &mut Motion, push: &mut Motion, now: Instant) {
    size.swing_to(48.0, LOOSE, now);
    // in units per second; it wobbles and comes back
    push.kick(-260.0, LOOSE, now);
}
```

`LOOSE.faster(1.4)` takes the same way in less time. `speed` tells how fast a number changes right now, to stretch or blur something on its way.

When the user turned "Animation effects" off in the settings of Windows, all of these go to the target at once. `animations_enabled` tells it for what you move without a `Motion`.

### Text

Parton has no text code of its own. Use [windows-text](https://crates.io/crates/windows-text) from Microsoft to lay out and measure text, and draw the layout on the frame:

```rust
use parton::Frame;
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, ID2D1Brush, ID2D1DCRenderTarget,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows_text::{TextFormat, TextLayout, Trimming, WordWrapping};

/// One line that ends with "…" when it is wider than 120.
fn label(frame: &Frame, text: &str, brush: &ID2D1Brush) {
    let format = TextFormat::new("Segoe UI", 13.0)
        .with_word_wrapping(WordWrapping::NoWrap)
        .with_trimming(Trimming::Character);
    let layout = TextLayout::new(text, &format, 120.0, 40.0);
    let target: &ID2D1DCRenderTarget = frame.as_interface();
    unsafe {
        target.DrawTextLayout(
            Vector2::new(16.0, 10.0),
            layout.as_interface::<IDWriteTextLayout>(),
            brush,
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
        );
    }
}
```

It uses the language of the user to choose between Chinese and Japanese glyphs. Call `with_locale` when the language of the text is known.

It panics instead of returning errors: on a negative width, so clamp the width of a shrinking window at 0, and when DirectWrite fails, for example on a Windows older than 10 version 1703. A panic in a window procedure ends the process.

## Controls

`parton-ui` is a crate of its own, so an app that only draws does not pay for it. You make the window, and hand its messages to a `Host`. You say which controls there are, in rows and columns, and get back the `id` of the one that was clicked. It keeps the small things: what is under the mouse, what has the focus, what is still moving. It also tells which part of the window has to be drawn again, so a moving switch does not cost a whole window.

It follows the light, dark or contrast theme of Windows, or takes colours and sizes of your own. Screen readers find them through [AccessKit](https://github.com/AccessKit/accesskit).

[docs/first-window.md](docs/first-window.md) goes through a first small app. To see all controls:

```sh
cargo run -p parton-ui --example controls
```

Two small apps, a list of things to do ([ui/examples/tasks.rs](ui/examples/tasks.rs)) and a settings window ([ui/examples/settings.rs](ui/examples/settings.rs)):

```sh
cargo run -p parton-ui --example tasks
cargo run -p parton-ui --example settings
```

For a window that also shows other things, leave out the `Host` and pass on the mouse, the keyboard and the frames to `Ui` yourself.

## Security

Parton opens no network connection, reads and writes no files, and keeps no user data. It calls Windows directly, which needs `unsafe` code, and every such block says why it is safe. Give `EffectSurface` only effects from your own build, never a file from somebody else: a shader is a program, and a bad one can keep the CPU busy without end.

Found a hole? [SECURITY.md](SECURITY.md) says how to report it in private.

## Development

Windows only, with Rust 1.85 or newer, and 1.88 for `parton-ui`. [CONTRIBUTING.md](CONTRIBUTING.md) has the checks that CI runs and the rules for the code, [docs/testing.md](docs/testing.md) what to try by hand, and [CHANGELOG.md](CHANGELOG.md) what changed.

## License

[MIT](LICENSE)
