use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, E_INVALIDARG, HMODULE, HWND};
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
    ID3D11DeviceContext,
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
    IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1,
};
use windows_core::{Error, Interface, Result};

use crate::surface::{LeakOnExit, check_dpi};

/// Draws frames with see-through parts for a window that moves or changes all the time, on the CPU.
///
/// The app creates the window with `WS_EX_NOREDIRECTIONBITMAP`, then shows, moves and sizes it.
/// Windows keeps the last frame, so draw only when something changes. The whole window takes clicks
/// and drops, also where the frame is transparent.
///
/// For a window that stands still, [`Surface`](crate::Surface) and
/// [`LayeredSurface`](crate::LayeredSurface) need less memory.
pub struct EffectSurface {
    hwnd: HWND,
    dpi: Cell<f32>,
    /// None after the devices were lost and could not be made again.
    devices: LeakOnExit<RefCell<Option<Rc<Devices>>>>,
}

/// Everything that is lost together.
struct Devices {
    direct3d: ID3D11Device,
    context: ID3D11DeviceContext,
    direct2d: ID2D1Device,
    compositor: IDCompositionDevice,
    visual: IDCompositionVisual,
    /// The picture is gone from the window without it.
    _target: IDCompositionTarget,
    canvas: RefCell<Option<Canvas>>,
}

/// The pictures that Windows shows in turn, and the one to draw next.
#[derive(Clone)]
struct Canvas {
    chain: IDXGISwapChain1,
    next: ID2D1Bitmap1,
    size: (u32, u32),
}

/// One frame of an [`EffectSurface`] being drawn. It ends when the paint closure returns.
pub struct EffectFrame<'a> {
    context: &'a ID2D1DeviceContext,
}

impl EffectSurface {
    /// `dpi` is the DPI of the window, 96 at 100% scaling. A window can have one such surface.
    pub fn new(hwnd: *mut c_void, dpi: f32) -> Result<Self> {
        check_dpi(dpi)?;
        let hwnd = HWND(hwnd);
        let devices = Devices::new(hwnd)?;
        Ok(Self {
            hwnd,
            dpi: Cell::new(dpi),
            devices: LeakOnExit::new(RefCell::new(Some(Rc::new(devices)))),
        })
    }

    /// Call it when the window gets `WM_DPICHANGED`, then draw again. A refused DPI changes nothing.
    pub fn set_dpi(&self, dpi: f32) -> Result<()> {
        check_dpi(dpi)?;
        self.dpi.set(dpi);
        Ok(())
    }

    /// Draws one frame and gives it to the window, at its top left corner.
    ///
    /// `size` is in pixels, and an empty one is refused. `paint` draws in units of 1/96 inch, and
    /// every frame starts fully transparent. If it fails, its error is returned and the window keeps
    /// its last frame.
    ///
    /// When the devices are lost, the surface makes new ones and runs `paint` once more. Create
    /// brushes and bitmaps inside `paint`: they only work with the devices of the frame they were
    /// made in.
    pub fn draw<R>(
        &self,
        size: (u32, u32),
        mut paint: impl FnMut(&EffectFrame) -> Result<R>,
    ) -> Result<R> {
        if size.0 == 0 || size.1 == 0 {
            return Err(E_INVALIDARG.into());
        }
        match self.draw_once(size, &mut paint) {
            Err(e) if is_lost(&e) => {
                // First: a window can't have the new devices while the old ones are there.
                self.devices.take();
                self.draw_once(size, &mut paint)
            }
            drawn => drawn,
        }
    }

    fn draw_once<R>(
        &self,
        size: (u32, u32),
        paint: &mut impl FnMut(&EffectFrame) -> Result<R>,
    ) -> Result<R> {
        // A clone, so `paint` may call back into this surface without a borrow panic.
        let devices = self.devices.borrow().clone();
        let devices = match devices {
            Some(devices) => devices,
            None => {
                let devices = Rc::new(Devices::new(self.hwnd)?);
                self.devices.replace(Some(devices.clone()));
                devices
            }
        };
        let (canvas, painted) = devices.paint(size, self.dpi.get(), paint)?;
        // SAFETY: no input. A status such as "the window is covered" is no error.
        unsafe { canvas.chain.Present(0, DXGI_PRESENT(0)) }.ok()?;
        Ok(painted)
    }
}

impl Devices {
    fn new(hwnd: HWND) -> Result<Self> {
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
            let dxgi: IDXGIDevice = direct3d.cast()?;
            let compositor: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let target = compositor.CreateTargetForHwnd(hwnd, true)?;
            let visual = compositor.CreateVisual()?;
            target.SetRoot(&visual)?;
            Ok(Self {
                direct2d: D2D1CreateDevice(&dxgi, None)?,
                direct3d,
                context: context.expect("no error, so there is a context"),
                compositor,
                visual,
                _target: target,
                canvas: RefCell::new(None),
            })
        }
    }

    /// Draws the frame, but does not show it yet.
    fn paint<R>(
        &self,
        size: (u32, u32),
        dpi: f32,
        paint: &mut impl FnMut(&EffectFrame) -> Result<R>,
    ) -> Result<(Canvas, R)> {
        let canvas = self.canvas(size)?;
        // A new context for every frame, so nothing is left from the last one: no transform, no clip,
        // no frame that a panic left open.
        // SAFETY: the context and its target live until the frame ends.
        let context = unsafe {
            let context = self
                .direct2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            context.SetTarget(&canvas.next);
            context.SetDpi(dpi, dpi);
            // ClearType needs to know what is behind the text.
            context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            context.BeginDraw();
            context.Clear(None);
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

    fn canvas(&self, size: (u32, u32)) -> Result<Canvas> {
        // Taken out, so nothing broken stays behind when a call below fails.
        let canvas = match self.canvas.take() {
            Some(canvas) if canvas.size == size => canvas,
            Some(Canvas { chain, next, .. }) => {
                // Windows refuses a new size while anything still holds a picture of the old one.
                drop(next);
                // SAFETY: no input but numbers. Zero and "unknown" keep what the chain has.
                unsafe {
                    self.context.Flush();
                    let flags = DXGI_SWAP_CHAIN_FLAG(0);
                    chain.ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, flags)?;
                }
                self.canvas_of(chain, size)?
            }
            None => {
                let chain = self.chain(size)?;
                // SAFETY: the visual keeps the chain alive.
                unsafe {
                    self.visual.SetContent(&chain)?;
                    self.compositor.Commit()?;
                }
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
        // SAFETY: `properties` outlives the call.
        let next = unsafe {
            // Number 0 is always the one to draw next.
            let picture: IDXGISurface = chain.GetBuffer(0)?;
            self.direct2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?
                .CreateBitmapFromDxgiSurface(&picture, Some(&properties))?
        };
        Ok(Canvas { chain, next, size })
    }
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

    use super::*;
    use windows::Foundation::Numerics::Vector2;
    use windows::Win32::Foundation::E_FAIL;
    use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_ALIASED, D2D1_DRAW_TEXT_OPTIONS_NONE,
    };
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC,
        D3D11_USAGE_STAGING, ID3D11Texture2D,
    };
    use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
    };
    use windows::core::w;
    use windows_text::{TextFormat, TextLayout};

    /// A window that is never shown.
    pub(super) struct Hidden(pub(super) HWND);

    impl Hidden {
        pub(super) fn new() -> Self {
            let style = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW;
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
            mut paint: impl FnMut(&EffectFrame) -> Result<()>,
        ) -> Result<Vec<u32>> {
            let devices = self.devices.borrow().clone().unwrap();
            let (canvas, ()) = devices.paint(size, self.dpi.get(), &mut paint)?;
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
        let surface = EffectSurface::new(window.0.0, 96.0).unwrap();
        for _ in 0..3 {
            let pixels = surface
                .picture((40, 30), |frame| {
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
                .draw((40, 30), |frame| fill(frame, [0.0, 0.0, 40.0, 30.0], 1.0))
                .unwrap();
        }
    }

    #[test]
    fn text_has_no_coloured_edges() {
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0).unwrap();
        let format = TextFormat::new("Segoe UI", 20.0);
        let layout = TextLayout::new("William", &format, 200.0, 40.0);
        let pixels = surface
            .picture((200, 40), |frame| {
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
        let surface = EffectSurface::new(window.0.0, 96.0).unwrap();
        for (dpi, size) in [
            (96.0, 40),
            (144.0, 60),
            (144.0, 25),
            (96.0, 200),
            (96.0, 40),
        ] {
            surface.set_dpi(dpi).unwrap();
            let square = |frame: &EffectFrame| fill(frame, [0.0, 0.0, 16.0, 16.0], 1.0);
            let pixels = surface.picture((size, size), square).unwrap();
            assert_eq!(pixels.len(), (size * size) as usize);
            let edge = (16.0 * dpi / 96.0) as usize;
            let row = &pixels[..size as usize];
            assert_eq!((row[edge - 1], row[edge]), (0xFFFFFFFF, 0), "{dpi} {size}");
            surface.draw((size, size), square).unwrap();
        }
    }

    #[test]
    fn a_frame_starts_clean_after_one_that_went_wrong() {
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0).unwrap();
        // leaves a clip and another antialiasing behind
        let clip = |frame: &EffectFrame| unsafe {
            let context: &ID2D1DeviceContext = frame.as_interface();
            context.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            context.PushAxisAlignedClip(&D2D_RECT_F::default(), D2D1_ANTIALIAS_MODE_ALIASED);
            fill(frame, [0.0, 0.0, 40.0, 30.0], 1.0)
        };
        let failed = surface.draw((40, 30), |frame| {
            clip(frame)?;
            Err::<(), _>(E_FAIL.into())
        });
        assert_eq!(failed.unwrap_err().code(), E_FAIL);
        assert!(surface.draw((40, 30), clip).is_err(), "a clip is left open");
        let panicked = catch_unwind(AssertUnwindSafe(|| {
            surface.draw((40, 30), |frame| -> Result<()> {
                clip(frame)?;
                resume_unwind(Box::new("on purpose"))
            })
        }));
        assert!(panicked.is_err());

        let square = |frame: &EffectFrame| fill(frame, [0.0, 0.0, 10.5, 10.0], 1.0);
        let pixels = surface.picture((40, 30), square).unwrap();
        assert_eq!(
            pixels[..12],
            [vec![0xFFFFFFFF; 10], vec![0x80808080, 0]].concat()
        );
    }

    #[test]
    fn lost_devices_are_made_again_and_the_frame_painted_again() {
        for loss in [D2DERR_RECREATE_TARGET, DXGI_ERROR_DEVICE_REMOVED] {
            let window = Hidden::new();
            let surface = EffectSurface::new(window.0.0, 96.0).unwrap();
            surface.set_dpi(144.0).unwrap();
            // kept alive, so new ones can't get the same address
            let mut devices = Vec::new();
            let mut draw = |lose: bool| {
                surface.draw((40, 30), |frame| {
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
            let pixels = surface.picture((40, 30), square).unwrap();
            assert_eq!((pixels[14], pixels[15]), (0xFFFFFFFF, 0));
        }
    }

    #[test]
    fn devices_lost_twice_in_a_row_are_an_error() {
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0).unwrap();
        for (error, times) in [(DXGI_ERROR_DEVICE_RESET, 2), (E_FAIL, 1)] {
            let mut runs = 0;
            let failed = surface.draw((40, 30), |_| {
                runs += 1;
                Err::<(), _>(error.into())
            });
            assert_eq!((failed.unwrap_err().code(), runs), (error, times));
            assert_eq!(surface.draw((40, 30), |_| Ok(())), Ok(()));
        }
    }

    #[test]
    fn painting_can_use_the_surface() {
        let window = Hidden::new();
        let surface = EffectSurface::new(window.0.0, 96.0).unwrap();
        let drawn = surface.draw((40, 30), |_| {
            surface.set_dpi(120.0)?;
            // may fail, but must not panic
            let _ = surface.draw((20, 20), |_| Ok(()));
            Ok(7)
        });
        assert!(drawn.is_err() || drawn == Ok(7));
        assert_eq!(surface.draw((40, 30), |_| Ok(1)), Ok(1));
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        let window = Hidden::new();
        let code = |result: Result<EffectSurface>| result.err().map(|e| e.code());
        for dpi in [0.0, -96.0, f32::NAN, f32::INFINITY] {
            assert_eq!(
                code(EffectSurface::new(window.0.0, dpi)),
                Some(E_INVALIDARG)
            );
        }
        assert!(EffectSurface::new(std::ptr::null_mut(), 96.0).is_err());

        let surface = EffectSurface::new(window.0.0, 96.0).unwrap();
        assert!(surface.set_dpi(0.0).is_err());
        for size in [(0, 10), (10, 0), (u32::MAX, 10)] {
            assert!(surface.draw(size, |_| Ok(())).is_err(), "{size:?}");
        }
        assert_eq!(surface.draw((10, 10), |_| Ok(())), Ok(()));
    }
}
