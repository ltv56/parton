//! A bar with drops that melt into it, drawn with `EffectSurface`.
//!
//! Run it with `cargo run --release -p effect-example`. Move the mouse over the bar, click it for drops,
//! right-click it to close it.
//!
//! There are two windows. The picture lets the mouse through, so the shadow and the drops are never in
//! the way. The mouse goes to an empty window that is exactly as big as the bar.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use parton::{EffectFrame, EffectSurface, FrameTimer, Motion, Shape, Spring, animations_enabled};
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::{D2D1_DRAW_TEXT_OPTIONS_NONE, ID2D1DeviceContext};
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, GetDpiForWindow,
    MDT_EFFECTIVE_DPI, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, IDC_ARROW, LWA_ALPHA,
    LoadCursorW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW,
    PostQuitMessage, QS_ALLINPUT, RegisterClassW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER,
    SetLayeredWindowAttributes, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_QUIT, WM_RBUTTONUP,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{Result, w};
use windows_text::{TextAlignment, TextFormat, TextLayout};

const DROPS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/drops.effect"));

/// Red, green, blue and alpha, with the colours already multiplied by alpha.
const FILL: [f32; 4] = [0.066, 0.07, 0.082, 0.94];
const TEXT: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 0.9,
    g: 0.89,
    b: 0.87,
    a: 1.0,
};

// In units of 1/96 inch.
const PICTURE: (f32, f32) = (440.0, 300.0);
const BAR: (f32, f32) = (220.0, 240.0);
const BAR_HALF: f32 = 150.0;
const BAR_RADIUS: f32 = 22.0;
const KNOB_RADIUS: f32 = 15.0;
/// How far the knob comes up from the middle of the bar.
const KNOB_UP: f32 = 30.0;
const DROP_RADIUS: f32 = 7.0;
const SHADOW_DARK: f32 = 0.45;
const SHADOW_BELOW: f32 = 6.0;
const SHADOW_WIDE: f32 = 22.0;
/// How close two shapes are when they start to melt together.
const MELT: f32 = 18.0;

const FOLLOW: Duration = Duration::from_millis(350);
/// Loose enough to swing a little when the knob comes up.
const KNOB: Spring = Spring {
    stiffness: 300.0,
    damping: 16.0,
};
/// How fast a click pushes the knob down.
const PUSH: f32 = -12.0;
/// In units per second, and per second again.
const GRAVITY: f32 = 900.0;
const DROPS_PER_CLICK: u32 = 6;
/// With the bar and the knob these are all the shapes that the effect has room for.
const MAX_DROPS: usize = 10;

struct Drop {
    from: f32,
    to: f32,
    speed: f32,
    start: Instant,
}

impl Drop {
    /// None when it is back in the bar.
    fn place(&self, now: Instant) -> Option<(f32, f32)> {
        let time = now.duration_since(self.start).as_secs_f32();
        let flight = 2.0 * self.speed / GRAVITY;
        let x = self.from + (self.to - self.from) * time / flight;
        let y = BAR.1 - self.speed * time + GRAVITY / 2.0 * time * time;
        (time < flight).then_some((x, y))
    }
}

struct App {
    bar: HWND,
    picture: HWND,
    surface: EffectSurface,
    label: TextLayout,
    size: Cell<(u32, u32)>,
    knob_x: Cell<Motion>,
    /// From 0 in the bar to 1, and a bit further when it swings.
    knob_up: Cell<Motion>,
    drops: RefCell<Vec<Drop>>,
    clicks: Cell<u32>,
    /// Whether another frame is needed.
    moving: Cell<bool>,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

fn app() -> Option<Rc<App>> {
    APP.with_borrow(Clone::clone)
}

impl App {
    fn new(bar: HWND, picture: HWND) -> Result<Self> {
        let format = TextFormat::new("Segoe UI", 14.0).with_alignment(TextAlignment::Center);
        Ok(Self {
            bar,
            picture,
            surface: EffectSurface::new(picture.0, 96.0, DROPS)?,
            label: TextLayout::new("Click for drops", &format, 2.0 * BAR_HALF, 40.0),
            size: Cell::new((1, 1)),
            knob_x: Cell::new(Motion::new(BAR.0)),
            knob_up: Cell::new(Motion::new(0.0)),
            drops: RefCell::new(Vec::new()),
            clicks: Cell::new(0),
            moving: Cell::new(false),
        })
    }

    /// `x` is where the mouse is in the picture, None when it is not over the bar.
    fn point(&self, x: Option<f32>, now: Instant) {
        let animated = animations_enabled();
        let duration = if animated { FOLLOW } else { Duration::ZERO };
        let (mut knob_x, mut knob_up) = (self.knob_x.get(), self.knob_up.get());
        if let Some(x) = x {
            let x = x.clamp(BAR.0 - BAR_HALF, BAR.0 + BAR_HALF);
            if knob_up.value(now) <= 0.0 {
                // nobody sees it, so it comes up where the mouse is
                knob_x = Motion::new(x);
            }
            knob_x.spring_to(x, duration, now);
        }
        let up = if x.is_some() { 1.0 } else { 0.0 };
        if animated {
            knob_up.swing_to(up, KNOB, now);
        } else {
            knob_up = Motion::new(up);
        }
        self.knob_x.set(knob_x);
        self.knob_up.set(knob_up);
        self.moving.set(true);
    }

    fn splash(&self, now: Instant) {
        if !animations_enabled() {
            return;
        }
        let mut knob_up = self.knob_up.get();
        knob_up.kick(PUSH, KNOB, now);
        self.knob_up.set(knob_up);
        let from = self.knob_x.get().value(now);
        let mut drops = self.drops.borrow_mut();
        for _ in 0..DROPS_PER_CLICK {
            let count = self.clicks.replace(self.clicks.get() + 1) as f32;
            // the golden ratio spreads them well without random numbers
            let (a, b) = (
                (count * 0.618_034).fract(),
                (count * 0.381_966 + 0.2).fract(),
            );
            drops.push(Drop {
                from,
                to: BAR.0 + (2.0 * a - 1.0) * BAR_HALF,
                speed: 380.0 + 200.0 * b,
                start: now,
            });
        }
        let too_many = drops.len().saturating_sub(MAX_DROPS);
        drops.drain(..too_many);
        self.moving.set(true);
    }

    /// Draws everything as it is `now`.
    fn draw(&self, now: Instant) -> Result<()> {
        self.draw_and(now, |_| Ok(()))
    }

    /// `look` gets the frame when all is drawn. The test reads its pixels there.
    fn draw_and<R>(
        &self,
        now: Instant,
        mut look: impl FnMut(&EffectFrame) -> Result<R>,
    ) -> Result<R> {
        let (knob_x, knob_up) = (self.knob_x.get(), self.knob_up.get());
        self.drops
            .borrow_mut()
            .retain(|drop| drop.place(now).is_some());
        let up = knob_up.value(now).max(0.0);
        // the middle, half the length of the straight part, the radius
        let mut shapes = vec![
            [BAR.0, BAR.1, BAR_HALF, BAR_RADIUS],
            // It grows on the way, or it would push the edge of the bar out while it hides.
            [
                knob_x.value(now),
                BAR.1 - up * KNOB_UP,
                0.0,
                up * KNOB_RADIUS,
            ],
        ];
        for drop in self.drops.borrow().iter() {
            let place = drop.place(now);
            shapes.extend(place.map(|(x, y)| [x, y, 0.0, DROP_RADIUS]));
        }
        self.moving.set(
            knob_x.is_moving(now) || knob_up.is_moving(now) || !self.drops.borrow().is_empty(),
        );

        // the same order as in drops.hlsl
        let mut params = vec![FILL, [SHADOW_DARK, SHADOW_BELOW, SHADOW_WIDE, MELT]];
        params.extend(&shapes);
        let reach = |&[x, y, half, radius]: &[f32; 4]| Shape {
            left: x - half,
            right: x + half,
            top: y,
            bottom: y,
            reach: radius + MELT,
            soft_reach: Some(radius + MELT + SHADOW_WIDE + SHADOW_BELOW),
        };
        let shapes: Vec<Shape> = shapes.iter().map(reach).collect();
        self.surface
            .draw(self.size.get(), &params, &shapes, |frame| {
                self.write(frame)?;
                look(frame)
            })
    }

    fn write(&self, frame: &EffectFrame) -> Result<()> {
        let context: &ID2D1DeviceContext = frame.as_interface();
        let top = BAR.1 - self.label.metrics().height / 2.0;
        unsafe {
            let brush = context.CreateSolidColorBrush(&TEXT, None)?;
            context.DrawTextLayout(
                Vector2::new(BAR.0 - BAR_HALF, top),
                self.label.as_interface::<IDWriteTextLayout>(),
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        Ok(())
    }

    /// Puts both windows at the bottom of the main screen.
    fn place(&self) -> Result<()> {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let screen = unsafe { MonitorFromWindow(HWND::default(), MONITOR_DEFAULTTOPRIMARY) };
        unsafe { GetMonitorInfoW(screen, &mut info).ok()? };
        // Not the DPI of a window: that one changes in the middle of a move to another screen.
        let (mut dpi, mut same) = (0, 0);
        unsafe { GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut same)? };
        self.surface.set_dpi(dpi as f32)?;
        let scale = dpi as f32 / 96.0;
        let pixels = |units: f32| (units * scale).round() as i32;
        let left = (info.rcWork.left + info.rcWork.right - pixels(PICTURE.0)) / 2;
        let top = info.rcWork.bottom - pixels(PICTURE.1);
        self.size
            .set((pixels(PICTURE.0) as u32, pixels(PICTURE.1) as u32));
        let half = BAR_HALF + BAR_RADIUS;
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        unsafe {
            SetWindowPos(
                self.picture,
                None,
                left,
                top,
                pixels(PICTURE.0),
                pixels(PICTURE.1),
                flags,
            )?;
            SetWindowPos(
                self.bar,
                None,
                left + pixels(BAR.0 - half),
                top + pixels(BAR.1 - BAR_RADIUS),
                pixels(2.0 * half),
                pixels(2.0 * BAR_RADIUS),
                flags,
            )
        }
    }
}

fn report(what: &str, result: Result<()>) {
    if let Err(e) = result {
        eprintln!("{what} failed: {e}");
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let Some(app) = app() else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    let now = Instant::now();
    match msg {
        WM_MOUSEMOVE => {
            let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
            let x = f32::from(lparam.0 as i16) / scale;
            app.point(Some(BAR.0 - BAR_HALF - BAR_RADIUS + x), now);
            // it has to be asked for again after every WM_MOUSELEAVE
            let mut leave = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            report("waiting for the mouse", unsafe {
                TrackMouseEvent(&mut leave)
            });
        }
        WM_MOUSELEAVE => app.point(None, now),
        WM_LBUTTONDOWN => app.splash(now),
        WM_RBUTTONUP => report("closing", unsafe { DestroyWindow(hwnd) }),
        WM_DPICHANGED | WM_DISPLAYCHANGE => {
            report("moving", app.place());
            app.moving.set(true);
        }
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

/// Draws while something moves, and sleeps when nothing does.
fn run(app: &App) -> Result<()> {
    let timer = FrameTimer::new()?;
    // The frame that the loop waits for. It stays when a message comes first.
    let mut frame = None;
    loop {
        if app.moving.get() && frame.is_none() {
            frame = Some(HANDLE(timer.next_frame()?));
        }
        let handles = frame.as_slice();
        let woken = unsafe {
            MsgWaitForMultipleObjectsEx(Some(handles), u32::MAX, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        if frame.is_some() && woken == WAIT_OBJECT_0 {
            frame = None;
            report("drawing", app.draw(Instant::now()));
        }
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            if message.message == WM_QUIT {
                return Ok(());
            }
            unsafe { DispatchMessageW(&message) };
        }
    }
}

fn main() -> Result<()> {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };
    let instance = unsafe { GetModuleHandleW(None)? }.into();
    let class = WNDCLASSW {
        lpfnWndProc: Some(wnd_proc),
        hInstance: instance,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        lpszClassName: w!("PartonEffectExample"),
        ..Default::default()
    };
    unsafe { RegisterClassW(&class) };
    let window = |style: WINDOW_EX_STYLE, owner: Option<HWND>| unsafe {
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | style,
            class.lpszClassName,
            w!("Parton effect"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            owner,
            None,
            Some(instance),
            None,
        )
    };
    let bar = window(WINDOW_EX_STYLE(0), None)?;
    // The bar owns the picture, so they close together. Both styles are needed to let the mouse
    // through, and a layered window stays hidden until it gets its opacity.
    let picture = window(WS_EX_LAYERED | WS_EX_TRANSPARENT, Some(bar))?;
    unsafe { SetLayeredWindowAttributes(picture, COLORREF(0), 255, LWA_ALPHA)? };

    let app = Rc::new(App::new(bar, picture)?);
    app.place()?;
    app.draw(Instant::now())?;
    APP.set(Some(app.clone()));
    for hwnd in [picture, bar] {
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
    }
    run(&app)
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Direct2D::Common::{D2D_SIZE_U, D2D1_PIXEL_FORMAT};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ, D2D1_BITMAP_PROPERTIES1,
        D2D1_MAP_OPTIONS_READ, ID2D1Bitmap,
    };
    use windows::core::Interface;

    use super::*;

    /// Every pixel of the frame as 0xAARRGGBB, top row first, with the colours multiplied by alpha.
    fn pixels(frame: &EffectFrame) -> Result<Vec<u32>> {
        let context: &ID2D1DeviceContext = frame.as_interface();
        unsafe {
            // or the copy misses what Direct2D has not drawn yet, such as the label
            context.Flush(None, None)?;
            let drawn: ID2D1Bitmap = context.GetTarget()?.cast()?;
            let D2D_SIZE_U { width, height } = drawn.GetPixelSize();
            let format: D2D1_PIXEL_FORMAT = drawn.GetPixelFormat();
            let properties = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: format,
                bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let copy = context.CreateBitmap(D2D_SIZE_U { width, height }, None, 0, &properties)?;
            copy.CopyFromBitmap(None, &drawn, None)?;
            let map = copy.Map(D2D1_MAP_OPTIONS_READ)?;
            let rows = (0..height as usize).flat_map(|y| {
                let row = map.bits.add(y * map.pitch as usize);
                std::slice::from_raw_parts(row.cast::<u32>(), width as usize).to_vec()
            });
            let pixels = rows.collect();
            copy.Unmap()?;
            Ok(pixels)
        }
    }

    #[test]
    fn the_label_and_a_drop_are_in_the_picture() {
        let hidden = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP,
                w!("Static"),
                w!(""),
                WS_POPUP,
                0,
                0,
                40,
                30,
                None,
                None,
                None,
                None,
            )
        };
        let hidden = hidden.unwrap();
        let app = App::new(hidden, hidden).unwrap();
        for scale in [1.0, 1.5] {
            let size = ((PICTURE.0 * scale) as usize, (PICTURE.1 * scale) as usize);
            app.size.set((size.0 as u32, size.1 as u32));
            app.surface.set_dpi(96.0 * scale).unwrap();
            let start = Instant::now();
            // the pixels of a part, given in units
            let part = |now, [left, top, right, bottom]: [f32; 4]| {
                let all = app.draw_and(now, pixels).unwrap();
                let at = |units: f32| (units * scale) as usize;
                let rows = all.chunks(size.0).take(at(bottom)).skip(at(top));
                rows.flat_map(|row| row[at(left)..at(right)].to_vec())
                    .collect::<Vec<u32>>()
            };
            let (left, right) = (BAR.0 - BAR_HALF, BAR.0 + BAR_HALF);
            let in_bar = [left, BAR.1 - 12.0, right, BAR.1 + 12.0];
            let above = [left, 20.0, right, BAR.1 - 80.0];

            let bar = part(start, in_bar);
            assert!(bar.iter().all(|pixel| pixel >> 24 >= 0xEF), "{scale}");
            let bright = bar.iter().filter(|&pixel| pixel & 0xFF > 0xA0).count();
            assert!(bright > 50, "the label at {scale}: {bright}");
            assert!(part(start, above).iter().all(|&pixel| pixel == 0));

            app.drops.borrow_mut().push(Drop {
                from: BAR.0,
                to: BAR.0,
                speed: 500.0,
                start,
            });
            let top = start + Duration::from_secs_f32(500.0 / GRAVITY);
            let flying = part(top, above);
            let dark = flying.iter().filter(|&pixel| pixel >> 24 >= 0xEF).count();
            assert!(
                dark as f32 > 100.0 * scale * scale,
                "a drop at {scale}: {dark}"
            );
            app.drops.borrow_mut().clear();
        }
        drop(app);
        unsafe { DestroyWindow(hidden) }.unwrap();
    }
}
