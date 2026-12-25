use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::time::Instant;

use windows::Win32::Foundation::{
    CloseHandle, D2DERR_RECREATE_TARGET, D2DERR_WRONG_STATE, E_INVALIDARG, HMODULE, HWND,
    WAIT_FAILED, WAIT_OBJECT_0,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateDevice,
    ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext,
};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
    ID3D11DeviceContext, ID3D11RenderTargetView, ID3D11Texture2D,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
    IDXGIDevice, IDXGIDevice2, IDXGIFactory2, IDXGISurface, IDXGISwapChain1,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows_core::{Error, Interface, Result};

use crate::frame_timer::FrameTimer;
use crate::surface::{LeakOnExit, check_dpi};

mod shader;
mod tiles;

use shader::Shader;
use tiles::MAX_SHAPES;
pub use tiles::Shape;

/// Draws an effect of the app, with see-through parts, for a window that moves or changes all the time.
/// The CPU does all the work.
///
/// The app creates the window with `WS_EX_NOREDIRECTIONBITMAP`, then shows, moves and sizes it.
/// Windows keeps the last frame, so draw only when something changes. The whole window takes clicks
/// and drops, also where the frame is transparent.
///
/// The effect is a pixel shader. The `parton-shader` crate compiles it in the build script of the app,
/// and says what it can use.
///
/// For a window without an effect, [`Surface`](crate::Surface) and
/// [`LayeredSurface`](crate::LayeredSurface) need less memory.
pub struct EffectSurface {
    hwnd: HWND,
    effect: Box<[u8]>,
    dpi: Cell<f32>,
    /// Where the next frame goes in the window.
    place: Cell<(i32, i32)>,
    painting: Cell<bool>,
    /// None after the devices were lost and could not be made again.
    devices: LeakOnExit<RefCell<Option<Rc<Devices>>>>,
}

/// Direct3D takes more, but a shader never sees them.
const MAX_PARAMS: usize = 4096;

/// Everything that is lost together.
struct Devices {
    direct3d: ID3D11Device,
    context: ID3D11DeviceContext,
    shader: Shader,
    direct2d: ID2D1Device,
    compositor: IDCompositionDevice,
    visual: IDCompositionVisual,
    /// The picture is gone from the window without it.
    _target: IDCompositionTarget,
    canvas: RefCell<Option<Canvas>>,
    timer: FrameTimer,
    /// When the screen has the last frame.
    on_screen: Cell<Option<Instant>>,
    /// What the window shows, and where. Not always the chain of `canvas`: that one can be new.
    shown: RefCell<Option<(IDXGISwapChain1, (i32, i32))>>,
}

/// The pictures that Windows shows in turn, and the one to draw next.
#[derive(Clone)]
struct Canvas {
    chain: IDXGISwapChain1,
    /// The same picture for Direct3D and for Direct2D.
    view: ID3D11RenderTargetView,
    next: ID2D1Bitmap1,
    size: (u32, u32),
}

/// What the effect shows in one frame.
#[derive(Clone, Copy)]
struct Scene<'a> {
    size: (u32, u32),
    place: (i32, i32),
    dpi: f32,
    params: &'a [[f32; 4]],
    shapes: &'a [Shape],
}

/// Ends the painting, also after a panic.
struct Painting<'a>(&'a Cell<bool>);

impl Drop for Painting<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

/// One frame of an [`EffectSurface`] being drawn. It ends when the paint closure returns.
pub struct EffectFrame<'a> {
    context: &'a ID2D1DeviceContext,
}

impl EffectSurface {
    /// `dpi` is the DPI of the window, 96 at 100% scaling. `effect` is what `parton-shader` made, and
    /// anything else is refused. A window can have one such surface.
    pub fn new(hwnd: *mut c_void, dpi: f32, effect: &[u8]) -> Result<Self> {
        check_dpi(dpi)?;
        let hwnd = HWND(hwnd);
        let devices = Devices::new(hwnd, effect)?;
        Ok(Self {
            hwnd,
            effect: effect.into(),
            dpi: Cell::new(dpi),
            place: Cell::new((0, 0)),
            painting: Cell::new(false),
            devices: LeakOnExit::new(RefCell::new(Some(Rc::new(devices)))),
        })
    }

    /// Call it when the window gets `WM_DPICHANGED`, then draw again. A refused DPI changes nothing.
    pub fn set_dpi(&self, dpi: f32) -> Result<()> {
        check_dpi(dpi)?;
        self.dpi.set(dpi);
        Ok(())
    }

    /// Puts the next frame somewhere else in the window, counted in pixels from the top left corner. The
    /// frame before it stays where it is until then, and what is outside the window is cut off.
    ///
    /// When a window moves, Windows shows its last frame at the new place for a moment. So for a picture
    /// that grows to the left or up, make the window large enough from the start: only the frames take
    /// memory. Then give each frame its size and place, and nothing wrong is ever on the screen.
    ///
    /// Every new place makes new pictures. To move something for many frames, draw it at another
    /// place in frames that stay where they are.
    pub fn set_place(&self, place: (i32, i32)) {
        self.place.set(place);
    }

    /// Draws one frame and gives it to the window, at its top left corner or where
    /// [`set_place`](Self::set_place) says.
    ///
    /// `size` is in pixels, and an empty one is refused. `params` are the numbers for the effect, at
    /// most 4096 rows. `shapes` tell where it has something to show, at most 32, and the rest of the frame
    /// stays transparent. `paint` then draws text and icons over the effect, in units of 1/96 inch. If it
    /// fails, its error is returned and the window keeps its last frame.
    ///
    /// When the devices are lost, the surface makes new ones and runs `paint` once more. Create
    /// brushes and bitmaps inside `paint`: they only work with the devices of the frame they were
    /// made in.
    ///
    /// The screen takes one frame at a time, so a second `draw` right after the first waits for it, as
    /// long as a frame at most. Draw once for each frame of a [`FrameTimer`] and it never does.
    ///
    /// A `draw` inside `paint` is refused. It can come from a window message, so draw later then.
    pub fn draw<R>(
        &self,
        size: (u32, u32),
        params: &[[f32; 4]],
        shapes: &[Shape],
        mut paint: impl FnMut(&EffectFrame) -> Result<R>,
    ) -> Result<R> {
        let empty = size.0 == 0 || size.1 == 0;
        if empty || params.len() > MAX_PARAMS || !shapes_make_sense(shapes) {
            return Err(E_INVALIDARG.into());
        }
        if self.painting.replace(true) {
            return Err(D2DERR_WRONG_STATE.into());
        }
        let _painting = Painting(&self.painting);
        let scene = Scene {
            size,
            place: self.place.get(),
            dpi: self.dpi.get(),
            params,
            shapes,
        };
        match self.draw_once(scene, &mut paint) {
            Err(e) if is_lost(&e) => {
                // First: a window can't have the new devices while the old ones are there.
                self.devices.take();
                self.draw_once(scene, &mut paint)
            }
            drawn => drawn,
        }
    }

    fn draw_once<R>(
        &self,
        scene: Scene,
        paint: &mut impl FnMut(&EffectFrame) -> Result<R>,
    ) -> Result<R> {
        // A clone, so `paint` may call back into this surface without a borrow panic.
        let devices = self.devices.borrow().clone();
        let devices = match devices {
            Some(devices) => devices,
            None => {
                let devices = Rc::new(Devices::new(self.hwnd, &self.effect)?);
                self.devices.replace(Some(devices.clone()));
                devices
            }
        };
        // Until then Windows still reads the picture that comes next. A graphics card would wait by
        // itself, but WARP draws right into it, and the screen shows a frame that is not ready.
        if let Some(on_screen) = devices.on_screen.get() {
            devices.timer.wait_until(on_screen)?;
        }
        let (canvas, painted) = devices.paint(scene, paint)?;
        devices.finish_drawing()?;
        // SAFETY: no input. A status such as "the window is covered" is no error.
        unsafe { canvas.chain.Present(0, DXGI_PRESENT(0)) }.ok()?;
        devices.show(&canvas.chain, scene.place)?;
        // Last: a new chain can miss the frame that was next before `show`.
        devices.on_screen.set(Some(devices.timer.next_time()));
        Ok(painted)
    }
}

impl Devices {
    fn new(hwnd: HWND, effect: &[u8]) -> Result<Self> {
        let (mut direct3d, mut context) = (None, None);
        // SAFETY: both places to write to outlive the call. `hwnd` is a handle, not a pointer:
        // Windows looks it up and refuses a bad one.
        unsafe {
            // A graphics driver would cost about 50 MB, and a quarter of a second to start.
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut direct3d),
                None,
                Some(&mut context),
            )?;
            let direct3d: ID3D11Device = direct3d.expect("no error, so there is a device");
            let context = context.expect("no error, so there is a context");
            let dxgi: IDXGIDevice = direct3d.cast()?;
            let compositor: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let target = compositor.CreateTargetForHwnd(hwnd, true)?;
            let visual = compositor.CreateVisual()?;
            target.SetRoot(&visual)?;
            Ok(Self {
                shader: Shader::new(&direct3d, &context, effect)?,
                direct2d: D2D1CreateDevice(&dxgi, None)?,
                direct3d,
                context,
                timer: FrameTimer::with(compositor.clone())?,
                on_screen: Cell::new(None),
                compositor,
                visual,
                _target: target,
                canvas: RefCell::new(None),
                shown: RefCell::new(None),
            })
        }
    }

    /// Draws the frame, but does not show it yet.
    fn paint<R>(
        &self,
        scene: Scene,
        paint: &mut impl FnMut(&EffectFrame) -> Result<R>,
    ) -> Result<(Canvas, R)> {
        let canvas = self.canvas(scene.size, scene.place)?;
        self.shader.run(&canvas.view, scene)?;
        // A new context for every frame, so nothing is left from the last one: no transform, no clip,
        // no frame that a panic left open.
        // SAFETY: the context and its target live until the frame ends.
        let context = unsafe {
            let context = self
                .direct2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            context.SetTarget(&canvas.next);
            context.SetDpi(scene.dpi, scene.dpi);
            // ClearType needs to know what is behind the text.
            context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            context.BeginDraw();
            context
        };
        let painted = paint(&EffectFrame { context: &context });
        // SAFETY: both arguments are optional.
        match unsafe { context.EndDraw(None, None) } {
            // Goes first: an error from `paint` may only be a result of the loss.
            Err(e) if is_lost(&e) => Err(e),
            ended => painted.and_then(|value| ended.map(|()| (canvas, value))),
        }
    }

    /// Puts the pictures of `chain` in the window. Only after the first one is drawn: until then the window
    /// keeps what it has.
    fn show(&self, chain: &IDXGISwapChain1, place: (i32, i32)) -> Result<()> {
        let next = (chain.clone(), place);
        if self.shown.borrow().as_ref() != Some(&next) {
            // SAFETY: the visual keeps the chain alive.
            unsafe {
                self.visual.SetContent(chain)?;
                self.visual.SetOffsetX2(place.0 as f32)?;
                self.visual.SetOffsetY2(place.1 as f32)?;
                self.compositor.Commit()?;
            }
            self.shown.replace(Some(next));
        }
        Ok(())
    }

    /// Direct3D draws on other threads. A frame that is not ready in time misses the screen. The one before
    /// it stays there then, and that is the picture the next frame is drawn into. And a new chain shows
    /// right away, ready or not.
    fn finish_drawing(&self) -> Result<()> {
        // SAFETY: no pointers, and the event is open until the wait is over. A drawing that takes a
        // second is stuck, and then the event stays open, since it can still be set.
        unsafe {
            let done = CreateEventW(None, true, false, None)?;
            self.direct3d
                .cast::<IDXGIDevice2>()?
                .EnqueueSetEvent(done)?;
            match WaitForSingleObject(done, 1000) {
                WAIT_OBJECT_0 => CloseHandle(done),
                WAIT_FAILED => Err(Error::from_thread()),
                _ => Ok(()),
            }
        }
    }

    fn canvas(&self, size: (u32, u32), place: (i32, i32)) -> Result<Canvas> {
        // Taken out, so nothing broken stays behind when a call below fails.
        let canvas = self.canvas.take();
        // A frame and a new place for its chain can reach the screen one after the other. A new chain
        // has its first frame already when it takes the place of the old one, so both change at once.
        let elsewhere = |canvas: &Canvas| match &*self.shown.borrow() {
            Some((chain, at)) => *chain == canvas.chain && *at != place,
            None => false,
        };
        let canvas = match canvas.filter(|canvas| !elsewhere(canvas)) {
            Some(canvas) if canvas.size == size => canvas,
            Some(Canvas {
                chain, view, next, ..
            }) => {
                // Windows refuses a new size while anything still holds a picture of the old one.
                drop((view, next));
                // SAFETY: no input but numbers. Zero and "unknown" keep what the chain has.
                unsafe {
                    self.context.ClearState();
                    self.context.Flush();
                    let flags = DXGI_SWAP_CHAIN_FLAG(0);
                    chain.ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, flags)?;
                }
                self.canvas_of(chain, size)?
            }
            None => {
                let chain = self.chain(size)?;
                self.canvas_of(chain, size)?
            }
        };
        self.canvas.replace(Some(canvas.clone()));
        Ok(canvas)
    }

    fn chain(&self, size: (u32, u32)) -> Result<IDXGISwapChain1> {
        let description = DXGI_SWAP_CHAIN_DESC1 {
            Width: size.0,
            Height: size.1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            ..Default::default()
        };
        // SAFETY: `description` outlives the call.
        unsafe {
            let dxgi: IDXGIDevice = self.direct3d.cast()?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            factory.CreateSwapChainForComposition(&self.direct3d, &description, None)
        }
    }

    fn canvas_of(&self, chain: IDXGISwapChain1, size: (u32, u32)) -> Result<Canvas> {
        let properties = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let mut view = None;
        // SAFETY: `properties` and the place for the view outlive the calls.
        let next = unsafe {
            // Number 0 is always the one to draw next.
            let picture: ID3D11Texture2D = chain.GetBuffer(0)?;
            self.direct3d
                .CreateRenderTargetView(&picture, None, Some(&mut view))?;
            let picture: IDXGISurface = picture.cast()?;
            self.direct2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?
                .CreateBitmapFromDxgiSurface(&picture, Some(&properties))?
        };
        Ok(Canvas {
            chain,
            view: view.expect("no error, so there is a view"),
            next,
            size,
        })
    }
}

fn shapes_make_sense(shapes: &[Shape]) -> bool {
    let finite = |shape: &Shape| {
        let sides = [shape.left, shape.top, shape.right, shape.bottom];
        let reaches = [shape.reach, shape.soft_reach.unwrap_or(0.0)];
        sides.iter().all(|side| side.is_finite())
            && reaches
                .iter()
                .all(|reach| reach.is_finite() && *reach >= 0.0)
    };
    shapes.len() <= MAX_SHAPES && shapes.iter().all(finite)
}

fn is_lost(error: &Error) -> bool {
    [
        D2DERR_RECREATE_TARGET,
        DXGI_ERROR_DEVICE_REMOVED,
        DXGI_ERROR_DEVICE_RESET,
    ]
    .contains(&error.code())
}

impl EffectFrame<'_> {
    /// Borrows the device context as `ID2D1DeviceContext` from your own bindings, such as the
    /// `windows` crate. Any other interface fails to build.
    pub fn as_interface<T: Interface>(&self) -> &T {
        self.context.as_interface()
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use super::*;
    use windows::Foundation::Numerics::Vector2;
    use windows::Win32::Foundation::{COLORREF, E_FAIL};
    use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_ALIASED, D2D1_DRAW_TEXT_OPTIONS_NONE,
    };
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC,
        D3D11_USAGE_STAGING,
    };
    use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
    use windows::Win32::Graphics::Dwm::DwmFlush;
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetPixel, ReleaseDC, SRCCOPY, SelectObject,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE, SWP_SHOWWINDOW,
        SetLayeredWindowAttributes, SetWindowPos, WINDOW_EX_STYLE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows::core::w;
    use windows_text::{TextFormat, TextLayout};

    /// One shape that covers any frame.
    const EVERYWHERE: [Shape; 1] = [Shape {
        left: 0.0,
        top: 0.0,
        right: 10_000.0,
        bottom: 10_000.0,
        reach: 0.0,
        soft_reach: None,
    }];

    /// An effect without soft parts.
    fn compile(source: &str) -> Vec<u8> {
        compile_soft(&format!(
            "float soft(float2 p, uint shapes) {{ return 0; }} {source}"
        ))
    }

    fn compile_soft(source: &str) -> Vec<u8> {
        parton_shader::compile(source, "test.hlsl").unwrap()
    }

    /// An effect that leaves the whole frame transparent.
    fn nothing() -> Vec<u8> {
        compile("float4 effect(float2 p, uint shapes, float layer) { return 0; }")
    }

    /// A window that is not shown, unless the test does it.
    pub(super) struct Hidden(pub(super) HWND);

    impl Hidden {
        pub(super) fn new() -> Self {
            Self::with(WINDOW_EX_STYLE(0))
        }

        /// In the corner of the screen. Clicks go through it.
        fn on_screen(side: i32) -> Self {
            let style = WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE;
            let window = Self::with(style);
            unsafe {
                SetLayeredWindowAttributes(window.0, COLORREF(0), 255, LWA_ALPHA).unwrap();
                let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
                SetWindowPos(window.0, Some(HWND_TOPMOST), 0, 0, side, side, flags).unwrap();
            }
            window
        }

        fn with(style: WINDOW_EX_STYLE) -> Self {
            let style = style | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW;
            let (class, title) = (w!("Static"), w!(""));
            let hwnd = unsafe {
                CreateWindowExW(
                    style, class, title, WS_POPUP, 0, 0, 40, 30, None, None, None, None,
                )
            };
            Self(hwnd.unwrap())
        }
    }

    impl Drop for Hidden {
        fn drop(&mut self) {
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }

    impl EffectSurface {
        /// Every pixel of the next frame as 0xAARRGGBB, top row first. The frame is not shown: what
        /// is on the screen can't be read back.
        fn picture(
            &self,
            size: (u32, u32),
            params: &[[f32; 4]],
            shapes: &[Shape],
            mut paint: impl FnMut(&EffectFrame) -> Result<()>,
        ) -> Result<Vec<u32>> {
            let devices = self.devices.borrow().clone().unwrap();
            let scene = Scene {
                size,
                place: self.place.get(),
                dpi: self.dpi.get(),
                params,
                shapes,
            };
            let (canvas, ()) = devices.paint(scene, &mut paint)?;
            Ok(devices.pixels(&canvas))
        }
    }

    impl Devices {
        fn pixels(&self, canvas: &Canvas) -> Vec<u32> {
            let mut copy = None;
            unsafe {
                let next: ID3D11Texture2D = canvas.chain.GetBuffer(0).unwrap();
                let mut description = D3D11_TEXTURE2D_DESC::default();
                next.GetDesc(&mut description);
                description.Usage = D3D11_USAGE_STAGING;
                description.BindFlags = 0;
                description.MiscFlags = 0;
                description.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                self.direct3d
                    .CreateTexture2D(&description, None, Some(&mut copy))
                    .unwrap();
                let copy = copy.unwrap();
                self.context.CopyResource(&copy, &next);
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                self.context
                    .Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                    .unwrap();
                let (width, height) = (canvas.size.0 as usize, canvas.size.1 as usize);
                let rows = (0..height).flat_map(|y| {
                    let row = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                    std::slice::from_raw_parts(row.cast::<u32>(), width).to_vec()
                });
                rows.collect()
            }
        }
    }

    fn fill(frame: &EffectFrame, [left, top, right, bottom]: [f32; 4], alpha: f32) -> Result<()> {
        let context: &ID2D1DeviceContext = frame.as_interface();
        let area = D2D_RECT_F {
            left,
            top,
            right,
            bottom,
        };
        unsafe {
            let brush = context.CreateSolidColorBrush(&white(alpha), None)?;
            context.FillRectangle(&area, &brush);
        }
        Ok(())
    }

    fn white(alpha: f32) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: alpha,
        }
    }

    #[test]
    fn what_is_not_painted_stays_see_through() {
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0, &nothing()).unwrap();
        for _ in 0..3 {
            let pixels = surface
                .picture((40, 30), &[], &EVERYWHERE, |frame| {
                    fill(frame, [10.0, 5.0, 20.0, 15.0], 1.0)?;
                    fill(frame, [20.0, 5.0, 30.0, 15.0], 0.5)
                })
                .unwrap();
            let pixel = |x: usize, y: usize| pixels[y * 40 + x];
            assert_eq!((pixel(0, 0), pixel(39, 29)), (0, 0));
            assert_eq!((pixel(9, 5), pixel(10, 5)), (0, 0xFFFFFFFF));
            // premultiplied: half white is stored as half grey
            assert_eq!(pixel(25, 10), 0x80808080);
            // the other picture of the chain is next
            surface
                .draw((40, 30), &[], &EVERYWHERE, |frame| {
                    fill(frame, [0.0, 0.0, 40.0, 30.0], 1.0)
                })
                .unwrap();
        }
    }

    #[test]
    fn the_effect_knows_the_place_of_every_pixel() {
        // red and green count the pixels, blue and alpha tell the size of the frame
        let effect = compile(
            "float4 effect(float2 p, uint shapes, float layer) {
                float2 pixel = p / FramePixel - .5;
                return float4(pixel / 255, FrameSize / FramePixel / 255);
            }",
        );
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0, &effect).unwrap();
        for (dpi, (width, height)) in [(96.0, (40, 30)), (144.0, (50, 21)), (120.0, (50, 21))] {
            surface.set_dpi(dpi).unwrap();
            let pixels = surface
                .picture((width, height), &[], &EVERYWHERE, |_| Ok(()))
                .unwrap();
            let want = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
            let want: Vec<u32> = want
                .map(|(x, y)| height << 24 | x << 16 | y << 8 | width)
                .collect();
            assert!(pixels == want, "{dpi}");
        }
    }

    /// Dots that melt together, each with its own reach, against the same dots that all reach
    /// everywhere.
    #[test]
    fn leaving_out_far_shapes_does_not_change_the_picture() {
        let effect = compile(
            "cbuffer App : register(b1) { float4 Dot[5]; };
            float4 effect(float2 p, uint shapes, float layer) {
                float d = 1000;
                EACH_SHAPE(i, shapes) {
                    float one = distance(p, Dot[i].xy) - Dot[i].z;
                    float h = max(6 - abs(d - one), 0) / 6;
                    d = min(d, one) - h * h * 1.5;
                }
                return saturate(.5 - d / FramePixel) * float4(.2, .5, 1, 1);
            }",
        );
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0, &effect).unwrap();
        for (dpi, step) in [(96.0, 0.0), (96.0, 3.3), (120.0, 7.9), (192.0, 5.1)] {
            surface.set_dpi(dpi).unwrap();
            let dots = [
                (20.0, 20.0),
                (44.0, 22.0),
                (70.0, 40.0),
                (71.0, 71.0),
                (-3.0, 60.0),
            ];
            let dots = dots.map(|(x, y)| [x + step, y, 9.0 + step / 2.0, 0.0]);
            let shapes = dots.map(|[x, y, radius, _]| Shape {
                left: x,
                top: y,
                right: x,
                bottom: y,
                reach: radius + 6.0,
                soft_reach: None,
            });
            let size = ((90.0 * dpi / 96.0) as u32, (80.0 * dpi / 96.0) as u32);
            let tiled = surface.picture(size, &dots, &shapes, |_| Ok(())).unwrap();
            let all = [EVERYWHERE[0]; 5];
            let whole = surface.picture(size, &dots, &all, |_| Ok(())).unwrap();
            assert!(whole.contains(&0) && whole.contains(&0xFF3380FF), "{dpi}");
            assert!(tiled == whole, "{dpi} {step}");
        }
    }

    /// A glow around three moving dots, against the same glow worked out for every pixel.
    #[test]
    fn soft_parts_look_the_same_on_the_coarse_grid() {
        let glow = "cbuffer App : register(b1) { float4 Dot[3]; };
            float soft(float2 p, uint shapes) {
                float sum = 0;
                EACH_SHAPE(i, shapes) {
                    float2 d = p - Dot[i].xy;
                    sum += Dot[i].z * smoothstep(0, 1, saturate(1 - length(d) / Dot[i].w));
                }
                return sum;
            }
            float4 effect(float2 p, uint shapes, float layer) ";
        let coarse = compile_soft(&format!("{glow} {{ return layer; }}"));
        let exact = compile_soft(&format!("{glow} {{ return soft(p, shapes); }}"));
        let window = Hidden::new();
        let coarse = EffectSurface::new(window.0.0, 96.0, &coarse).unwrap();
        let other = Hidden::new();
        let exact = EffectSurface::new(other.0.0, 96.0, &exact).unwrap();
        for (step, dpi) in [90.0, 96.0, 120.0, 144.0, 168.0, 192.0, 300.0, 400.0]
            .into_iter()
            .enumerate()
        {
            coarse.set_dpi(dpi).unwrap();
            exact.set_dpi(dpi).unwrap();
            let moved = step as f32 * 5.3;
            let dots = [
                [20.0 + moved, 30.0, 0.5, 24.0],
                [60.0, 20.0 + moved, 0.4, 20.0],
                [99.0, 70.0, 0.6, 30.0],
            ];
            let shapes = |soft: bool| {
                dots.map(|[x, y, _, reach]| Shape {
                    left: x,
                    top: y,
                    right: x,
                    bottom: y,
                    reach: if soft { 0.0 } else { reach },
                    soft_reach: soft.then_some(reach),
                })
            };
            let size = ((103.0 * dpi / 96.0) as u32, (81.0 * dpi / 96.0) as u32);
            let fast = coarse.picture(size, &dots, &shapes(true), |_| Ok(()));
            let slow = exact.picture(size, &dots, &shapes(false), |_| Ok(()));
            let alpha = |pixels: Result<Vec<u32>>| -> Vec<u32> {
                pixels.unwrap().iter().map(|pixel| pixel >> 24).collect()
            };
            let (fast, slow) = (alpha(fast), alpha(slow));
            assert!(slow.contains(&0) && slow.iter().any(|&alpha| alpha > 120));
            let off = fast.iter().zip(&slow).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(off.unwrap() <= 3, "{dpi}: {off:?}");
        }
    }

    #[test]
    fn the_soft_layer_is_in_its_place_and_goes_away() {
        let ramp = compile_soft(
            "float soft(float2 p, uint shapes) { return (p.x + p.y) / FrameSize.x / 2; }
            float4 effect(float2 p, uint shapes, float layer) { return layer; }",
        );
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0, &ramp).unwrap();
        let soft = [Shape {
            soft_reach: Some(0.0),
            ..EVERYWHERE[0]
        }];
        for (dpi, width, height) in [(96.0, 101, 57), (144.0, 100, 57), (192.0, 103, 58)] {
            surface.set_dpi(dpi).unwrap();
            let pixels = surface
                .picture((width, height), &[], &soft, |_| Ok(()))
                .unwrap();
            // The outer pixels have no points on both sides.
            for (y, x) in (4..height - 4).flat_map(|y| (4..width - 4).map(move |x| (y, x))) {
                let want = (x + y + 1) as f32 / width as f32 / 2.0 * 255.0;
                let seen = pixels[(y * width + x) as usize] >> 24;
                assert!(
                    (seen as f32 - want).abs() <= 1.5,
                    "{dpi} {x} {y}: {seen} {want}"
                );
            }
            let pixels = surface
                .picture((width, height), &[], &EVERYWHERE, |_| Ok(()))
                .unwrap();
            assert!(pixels.iter().all(|&pixel| pixel == 0), "{dpi}");
        }
    }

    #[test]
    fn without_shapes_there_is_no_effect() {
        let window = Hidden::new();
        let white = compile("float4 effect(float2 p, uint shapes, float layer) { return 1; }");
        let surface = EffectSurface::new(window.0.0, 96.0, &white).unwrap();
        for (shapes, want) in [
            (&EVERYWHERE[..], u32::MAX),
            (&[], 0),
            (&EVERYWHERE, u32::MAX),
        ] {
            let pixels = surface.picture((20, 20), &[], shapes, |_| Ok(())).unwrap();
            assert_eq!(pixels, [want; 400]);
        }
    }

    #[test]
    fn shapes_that_make_no_sense_are_refused() {
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0, &nothing()).unwrap();
        let draw = |shapes: &[Shape]| surface.draw((40, 30), &[], shapes, |_| Ok(()));
        assert_eq!(draw(&[EVERYWHERE[0]; 32]), Ok(()));
        let shape = EVERYWHERE[0];
        for shapes in [
            &[shape; 33][..],
            &[Shape {
                left: f32::NAN,
                ..shape
            }],
            &[
                shape,
                Shape {
                    bottom: f32::INFINITY,
                    ..shape
                },
            ],
            &[Shape {
                reach: f32::NAN,
                ..shape
            }],
            &[Shape {
                reach: -1.0,
                ..shape
            }],
            &[Shape {
                soft_reach: Some(-1.0),
                ..shape
            }],
            &[Shape {
                soft_reach: Some(f32::INFINITY),
                ..shape
            }],
        ] {
            assert_eq!(draw(shapes).unwrap_err().code(), E_INVALIDARG);
        }
    }

    #[test]
    fn the_effect_works_in_units_of_the_layout() {
        let effect = compile(
            "float4 effect(float2 p, uint shapes, float layer) { return float4(p, FrameSize.x, FramePixel * 100) / 255; }",
        );
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0, &effect).unwrap();
        // the middle of the pixel at 30, 12 and the width of 60 pixels, at 100% and 200%
        for (dpi, want) in [(96.0, 0x641F0D3C), (192.0, 0x320F061E)] {
            surface.set_dpi(dpi).unwrap();
            let pixels = surface
                .picture((60, 20), &[], &EVERYWHERE, |_| Ok(()))
                .unwrap();
            let seen = pixels[12 * 60 + 30];
            let near = seen.to_be_bytes().into_iter().zip(u32::to_be_bytes(want));
            let near = near.map(|(a, b)| a.abs_diff(b)).max().unwrap() <= 1;
            assert!(near, "{dpi}: {seen:08x}, want {want:08x}");
        }
    }

    #[test]
    fn a_frame_that_was_not_shown_can_change_its_size() {
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0, &nothing()).unwrap();
        for size in [10, 50, 20, 21, 300] {
            for keep in [true, false] {
                let failed = surface.draw((size + u32::from(keep), 5), &[], &EVERYWHERE, |frame| {
                    fill(frame, [0.0, 0.0, 9.0, 9.0], 1.0)?;
                    Err::<(), _>(E_FAIL.into())
                });
                assert_eq!(failed.unwrap_err().code(), E_FAIL, "{size}");
            }
        }
    }

    #[test]
    fn the_params_can_change_between_frames() {
        let effect = compile(
            "cbuffer App : register(b1) { float4 Row[3]; };
            float4 effect(float2 p, uint shapes, float layer) { return Row[p.x]; }",
        );
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0, &effect).unwrap();
        let (a, b, c) = (
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0, 1.0],
        );
        let (red, green, blue) = (0xFFFF0000, 0xFF00FF00, 0xFF0000FF);
        for (params, want) in [
            (&[a, b, c][..], [red, green, blue]),
            (&[c, b, a], [blue, green, red]),
            // what is not given counts as zero
            (&[b], [green, 0, 0]),
            (&[], [0, 0, 0]),
            (&[a, a, a, a], [red, red, red]),
        ] {
            let pixels = surface
                .picture((3, 1), params, &EVERYWHERE, |_| Ok(()))
                .unwrap();
            assert_eq!(pixels, want);
            assert_eq!(
                surface.draw((3, 1), params, &EVERYWHERE, |_| Ok(())),
                Ok(())
            );
        }
        assert_eq!(
            surface.draw((3, 1), &vec![a; 4096], &EVERYWHERE, |_| Ok(())),
            Ok(())
        );
        let refused = surface.draw((3, 1), &vec![a; 4097], &EVERYWHERE, |_| Ok(()));
        assert_eq!(refused.unwrap_err().code(), E_INVALIDARG);
    }

    #[test]
    fn painting_goes_over_the_effect() {
        let window = Hidden::new();
        let red = compile(
            "float4 effect(float2 p, uint shapes, float layer) { return float4(1, 0, 0, 1); }",
        );
        let surface = EffectSurface::new(window.0.0, 96.0, &red).unwrap();
        for _ in 0..3 {
            let half = |frame: &EffectFrame| fill(frame, [0.0, 0.0, 1.0, 1.0], 0.5);
            let pixels = surface.picture((2, 1), &[], &EVERYWHERE, half).unwrap();
            assert_eq!(pixels, [0xFFFF8080, 0xFFFF0000]);
            surface.draw((2, 1), &[], &EVERYWHERE, half).unwrap();
        }
    }

    #[test]
    fn what_the_helper_did_not_make_is_refused() {
        let window = Hidden::new();
        let good = nothing();
        let mut broken = good.clone();
        *broken.last_mut().unwrap() ^= 1;
        let half = &good[..good.len() / 2];
        for effect in [&[], b"float4 effect()".as_slice(), half, &broken] {
            assert!(EffectSurface::new(window.0.0, 96.0, effect).is_err());
        }
        assert!(EffectSurface::new(window.0.0, 96.0, &good).is_ok());
    }

    #[test]
    fn text_has_no_coloured_edges() {
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0, &nothing()).unwrap();
        let format = TextFormat::new("Segoe UI", 20.0);
        let layout = TextLayout::new("William", &format, 200.0, 40.0);
        let pixels = surface
            .picture((200, 40), &[], &EVERYWHERE, |frame| {
                let context: &ID2D1DeviceContext = frame.as_interface();
                unsafe {
                    context.DrawTextLayout(
                        Vector2::default(),
                        layout.as_interface::<IDWriteTextLayout>(),
                        &context.CreateSolidColorBrush(&white(1.0), None)?,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                }
                Ok(())
            })
            .unwrap();
        assert!(pixels.iter().any(|&p| p >> 24 > 0xC0), "no text drawn");
        for pixel in pixels {
            let [b, g, r, a] = pixel.to_le_bytes();
            assert_eq!([r, g, b], [a; 3], "{pixel:08x}");
        }
    }

    #[test]
    fn the_size_and_the_dpi_can_change_between_frames() {
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0, &nothing()).unwrap();
        for (dpi, size) in [
            (96.0, 40),
            (144.0, 60),
            (144.0, 25),
            (96.0, 200),
            (96.0, 40),
        ] {
            surface.set_dpi(dpi).unwrap();
            let square = |frame: &EffectFrame| fill(frame, [0.0, 0.0, 16.0, 16.0], 1.0);
            let pixels = surface
                .picture((size, size), &[], &EVERYWHERE, square)
                .unwrap();
            assert_eq!(pixels.len(), (size * size) as usize);
            let edge = (16.0 * dpi / 96.0) as usize;
            let row = &pixels[..size as usize];
            assert_eq!((row[edge - 1], row[edge]), (0xFFFFFFFF, 0), "{dpi} {size}");
            surface
                .draw((size, size), &[], &EVERYWHERE, square)
                .unwrap();
        }
    }

    #[test]
    fn a_frame_starts_clean_after_one_that_went_wrong() {
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0, &nothing()).unwrap();
        // leaves a clip and another antialiasing behind
        let clip = |frame: &EffectFrame| unsafe {
            let context: &ID2D1DeviceContext = frame.as_interface();
            context.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            context.PushAxisAlignedClip(&D2D_RECT_F::default(), D2D1_ANTIALIAS_MODE_ALIASED);
            fill(frame, [0.0, 0.0, 40.0, 30.0], 1.0)
        };
        let failed = surface.draw((40, 30), &[], &EVERYWHERE, |frame| {
            clip(frame)?;
            Err::<(), _>(E_FAIL.into())
        });
        assert_eq!(failed.unwrap_err().code(), E_FAIL);
        assert!(
            surface.draw((40, 30), &[], &EVERYWHERE, clip).is_err(),
            "a clip is left open"
        );
        let panicked = catch_unwind(AssertUnwindSafe(|| {
            surface.draw((40, 30), &[], &EVERYWHERE, |frame| -> Result<()> {
                clip(frame)?;
                resume_unwind(Box::new("on purpose"))
            })
        }));
        assert!(panicked.is_err());

        let square = |frame: &EffectFrame| fill(frame, [0.0, 0.0, 10.5, 10.0], 1.0);
        let pixels = surface.picture((40, 30), &[], &EVERYWHERE, square).unwrap();
        assert_eq!(
            pixels[..12],
            [vec![0xFFFFFFFF; 10], vec![0x80808080, 0]].concat()
        );
    }

    #[test]
    fn lost_devices_are_made_again_and_the_frame_painted_again() {
        for loss in [D2DERR_RECREATE_TARGET, DXGI_ERROR_DEVICE_REMOVED] {
            let window = Hidden::new();
            let surface = EffectSurface::new(window.0.0, 96.0, &nothing()).unwrap();
            surface.set_dpi(144.0).unwrap();
            // kept alive, so new ones can't get the same address
            let mut devices = Vec::new();
            let mut draw = |lose: bool| {
                surface.draw((40, 30), &[], &EVERYWHERE, |frame| {
                    let context: &ID2D1DeviceContext = frame.as_interface();
                    devices.push(unsafe { context.GetDevice()? });
                    if lose && devices.len() == 1 {
                        return Err(loss.into());
                    }
                    Ok(())
                })
            };
            assert_eq!((draw(true), draw(false)), (Ok(()), Ok(())));
            assert_eq!(devices.len(), 3);
            assert_ne!(devices[0], devices[1]);
            assert_eq!(devices[1], devices[2]);
            // the new devices draw with the DPI of the old ones
            let square = |frame: &EffectFrame| fill(frame, [0.0, 0.0, 10.0, 10.0], 1.0);
            let pixels = surface.picture((40, 30), &[], &EVERYWHERE, square).unwrap();
            assert_eq!((pixels[14], pixels[15]), (0xFFFFFFFF, 0));
        }
    }

    #[test]
    fn devices_lost_twice_in_a_row_are_an_error() {
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0, &nothing()).unwrap();
        for (error, times) in [(DXGI_ERROR_DEVICE_RESET, 2), (E_FAIL, 1)] {
            let mut runs = 0;
            let failed = surface.draw((40, 30), &[], &EVERYWHERE, |_| {
                runs += 1;
                Err::<(), _>(error.into())
            });
            assert_eq!((failed.unwrap_err().code(), runs), (error, times));
            assert_eq!(surface.draw((40, 30), &[], &EVERYWHERE, |_| Ok(())), Ok(()));
        }
    }

    #[test]
    fn a_frame_inside_a_frame_is_refused() {
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0, &nothing()).unwrap();
        for size in [(40, 30), (20, 20)] {
            let drawn = surface.draw((40, 30), &[], &EVERYWHERE, |_| {
                surface.set_dpi(120.0)?;
                let inside = surface.draw(size, &[], &EVERYWHERE, |_| Ok(()));
                Ok(inside.unwrap_err().code())
            });
            assert_eq!(drawn, Ok(D2DERR_WRONG_STATE));
        }
        // a panic ends the frame as well
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            surface.draw((40, 30), &[], &EVERYWHERE, |_| -> Result<()> {
                panic!("on purpose")
            })
        }));
        assert!(panic.is_err());
        assert_eq!(surface.draw((40, 30), &[], &EVERYWHERE, |_| Ok(1)), Ok(1));
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        let window = Hidden::new();
        let code = |result: Result<EffectSurface>| result.err().map(|e| e.code());
        for dpi in [0.0, -96.0, f32::NAN, f32::INFINITY] {
            assert_eq!(
                code(EffectSurface::new(window.0.0, dpi, &nothing())),
                Some(E_INVALIDARG)
            );
        }
        assert!(EffectSurface::new(std::ptr::null_mut(), 96.0, &nothing()).is_err());

        let surface = EffectSurface::new(window.0.0, 96.0, &nothing()).unwrap();
        assert!(surface.set_dpi(0.0).is_err());
        for size in [(0, 10), (10, 0), (u32::MAX, 10)] {
            assert!(
                surface.draw(size, &[], &EVERYWHERE, |_| Ok(())).is_err(),
                "{size:?}"
            );
        }
        assert_eq!(surface.draw((10, 10), &[], &EVERYWHERE, |_| Ok(())), Ok(()));
    }

    #[test]
    fn a_frame_right_after_another_waits_for_the_screen() {
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0, &nothing()).unwrap();
        let draw = || surface.draw((40, 30), &[], &[], |_| Ok(())).unwrap();
        draw();
        let start = Instant::now();
        (0..10).for_each(|_| draw());
        // Not even the fastest screens show ten frames in this time.
        assert!(
            start.elapsed() > Duration::from_millis(15),
            "{:?}",
            start.elapsed()
        );
    }

    fn not_white(place: impl Fn(i32) -> i32 + Sync, draw: impl Fn()) -> (u32, u32) {
        let white = |colours: &[COLORREF]| colours.iter().all(|colour| colour.0 == 0x00ff_ffff);
        watch(place, |colours| !white(colours), draw)
    }

    fn mixed_colours(place: impl Fn(i32) -> i32 + Sync, draw: impl Fn()) -> (u32, u32) {
        let mixed = |colours: &[COLORREF]| colours.iter().any(|colour| *colour != colours[0]);
        watch(place, mixed, draw)
    }

    /// Draws for two seconds, much more often than the screen shows a frame. Returns how many frames of
    /// the screen were looked at, and how many were `wrong`, by the colours of five places on the diagonal.
    fn watch(
        place: impl Fn(i32) -> i32 + Sync,
        wrong_colours: impl Fn(&[COLORREF]) -> bool + Sync,
        draw: impl Fn(),
    ) -> (u32, u32) {
        draw();
        std::thread::sleep(Duration::from_millis(200));
        let done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let watcher = scope.spawn(|| {
                let (mut seen, mut wrong) = (0, 0);
                // One copy of the diagonal's square, since every look at the screen waits for it.
                let side = place(5) + 1;
                let (screen, copy, picture) = unsafe {
                    let screen = GetDC(None);
                    let copy = CreateCompatibleDC(Some(screen));
                    let picture = CreateCompatibleBitmap(screen, side, side);
                    SelectObject(copy, picture.into());
                    (screen, copy, picture)
                };
                while !done.load(Ordering::Relaxed) {
                    // waits for the next frame of the screen
                    unsafe { DwmFlush() }.unwrap();
                    unsafe { BitBlt(copy, 0, 0, side, side, Some(screen), 0, 0, SRCCOPY) }.unwrap();
                    let colour = |i| unsafe { GetPixel(copy, place(i), place(i)) };
                    seen += 1;
                    wrong += u32::from(wrong_colours(&[1, 2, 3, 4, 5].map(colour)));
                }
                unsafe {
                    let _ = DeleteDC(copy);
                    let _ = DeleteObject(picture.into());
                    ReleaseDC(None, screen);
                }
                (seen, wrong)
            });
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(2) {
                draw();
            }
            done.store(true, Ordering::Relaxed);
            watcher.join().unwrap()
        })
    }

    /// Needs a screen, and shows a window for two seconds.
    #[test]
    #[ignore]
    fn the_screen_never_shows_a_frame_that_is_not_ready() {
        const SIDE: i32 = 300;
        let window = Hidden::on_screen(SIDE);
        // Black first, and white over it, so black on the screen is a frame that is not ready.
        let black =
            "float4 effect(float2 p, uint shapes, float layer) { return float4(0, 0, 0, 1); }";
        let surface = EffectSurface::new(window.0.0, 96.0, &compile(black)).unwrap();
        let size = (SIDE as u32, SIDE as u32);
        let draw = || {
            let all = [0.0, 0.0, SIDE as f32, SIDE as f32];
            let white = |frame: &EffectFrame| fill(frame, all, 1.0);
            surface.draw(size, &[], &EVERYWHERE, white).unwrap();
        };
        let (seen, wrong) = not_white(|i| i * SIDE / 6, draw);
        assert!(seen > 20, "{seen}");
        assert_eq!(wrong, 0, "of {seen}");
    }

    /// Needs a screen, and shows a window for two seconds.
    #[test]
    #[ignore]
    fn a_slow_effect_is_not_shown_before_it_is_done() {
        const SIDE: i32 = 300;
        let window = Hidden::on_screen(SIDE);
        // White and black in turn, so two colours at once are a frame that is not ready.
        let slow = "cbuffer Turn : register(b1) { float White; float Loops; };
            float4 effect(float2 p, uint shapes, float layer) {
                float x = p.x;
                for (int i = 0; i < int(Loops); i++) x = sin(x + p.y);
                return float4(White.xxx + x * 1e-9, 1);
            }";
        let surface = EffectSurface::new(window.0.0, 96.0, &compile(slow)).unwrap();
        let size = (SIDE as u32, SIDE as u32);
        let turn = Cell::new(0);
        let draw = || {
            turn.set(turn.get() + 1);
            // Around as long as the screen shows a frame, on the PC this was written on. That is when
            // a frame just misses the screen, and the one before it stays there while the next begins.
            let loops = 40 + turn.get() % 16 * 4;
            let white = [[(turn.get() % 2) as f32, loops as f32, 0.0, 0.0]];
            surface.draw(size, &white, &EVERYWHERE, |_| Ok(())).unwrap();
        };
        let (seen, mixed) = mixed_colours(|i| i * SIDE / 6, draw);
        assert!(seen > 20, "{seen}");
        assert_eq!(mixed, 0, "of {seen}");
    }

    /// Needs a screen, and shows a window for two seconds.
    #[test]
    #[ignore]
    fn a_new_place_and_its_frame_show_together() {
        let window = Hidden::on_screen(300);
        let surface = EffectSurface::new(window.0.0, 96.0, &nothing()).unwrap();
        // A white square that stays where it is, in a small frame and in a large one.
        let large = Cell::new(false);
        let draw = || {
            large.set(!large.get());
            let (place, size) = if large.get() { (0, 300) } else { (100, 100) };
            let from = (100 - place) as f32;
            let square = [from, from, from + 100.0, from + 100.0];
            surface.set_place((place, place));
            let white = |frame: &EffectFrame| fill(frame, square, 1.0);
            surface.draw((size, size), &[], &[], white).unwrap();
        };
        let (seen, wrong) = not_white(|i| 100 + i * 100 / 6, draw);
        assert!(seen > 20, "{seen}");
        assert_eq!(wrong, 0, "of {seen}");
    }
}
