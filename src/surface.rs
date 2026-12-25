use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::ops::Deref;

use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, E_INVALIDARG, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE, D2D1_ALPHA_MODE_IGNORE, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1CreateFactory, ID2D1DCRenderTarget,
    ID2D1DrawingStateBlock, ID2D1Factory,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::HDC;
use windows_core::{Error, Interface, Result};

/// Draws opaque frames with Direct2D on the CPU.
///
/// The default Direct2D mode loads the graphics driver into the process, which costs far more
/// memory than a small window needs.
pub struct Surface {
    d2d: LeakOnExit<Direct2D>,
    alpha: D2D1_ALPHA_MODE,
    dpi: Cell<f32>,
}

struct Direct2D {
    factory: ID2D1Factory,
    default_state: ID2D1DrawingStateBlock,
    target: RefCell<ID2D1DCRenderTarget>,
}

/// One frame being drawn. It ends when the paint closure returns.
pub struct Frame<'a> {
    target: &'a ID2D1DCRenderTarget,
}

impl Surface {
    /// `dpi` is the DPI of the window, 96 at 100% scaling.
    pub fn new(dpi: f32) -> Result<Self> {
        Self::with_alpha(dpi, D2D1_ALPHA_MODE_IGNORE)
    }

    pub(crate) fn with_alpha(dpi: f32, alpha: D2D1_ALPHA_MODE) -> Result<Self> {
        check_dpi(dpi)?;
        // SAFETY: this factory has no locks of its own. `Surface` is not `Sync`, so only one thread at
        // a time can use it.
        let factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let d2d = Direct2D {
            // SAFETY: no input, both arguments are optional.
            default_state: unsafe { factory.CreateDrawingStateBlock(None, None)? },
            target: RefCell::new(create_target(&factory, alpha)?),
            factory,
        };
        Ok(Self {
            d2d: LeakOnExit::new(d2d),
            alpha,
            dpi: Cell::new(dpi),
        })
    }

    /// Call it when the window gets `WM_DPICHANGED`, then repaint. It takes effect on the next
    /// frame. A refused DPI changes nothing.
    pub fn set_dpi(&self, dpi: f32) -> Result<()> {
        check_dpi(dpi)?;
        self.dpi.set(dpi);
        Ok(())
    }

    /// Draws one frame on `hdc`, an `HDC` such as the one `BeginPaint` returns.
    ///
    /// `width` and `height` are in pixels. `paint` draws in units of 1/96 inch. If it fails, its
    /// error is returned and the surface can still draw the next frame. Every frame starts with the
    /// default transform and antialiasing.
    ///
    /// When Windows asks for a new render target, the surface builds one and runs `paint` once
    /// more. Create brushes and bitmaps inside `paint`: they only work with the target of the
    /// frame they were made in.
    pub fn draw<R>(
        &self,
        hdc: *mut c_void,
        width: u32,
        height: u32,
        mut paint: impl FnMut(&Frame) -> Result<R>,
    ) -> Result<R> {
        let area = RECT {
            left: 0,
            top: 0,
            right: i32::try_from(width).map_err(|_| E_INVALIDARG)?,
            bottom: i32::try_from(height).map_err(|_| E_INVALIDARG)?,
        };
        match self.draw_once(HDC(hdc), &area, &mut paint) {
            Err(e) if is_lost(&e) => {
                let target = create_target(&self.d2d.factory, self.alpha)?;
                self.d2d.target.replace(target);
                self.draw_once(HDC(hdc), &area, &mut paint)
            }
            drawn => drawn,
        }
    }

    fn draw_once<R>(
        &self,
        hdc: HDC,
        area: &RECT,
        paint: &mut impl FnMut(&Frame) -> Result<R>,
    ) -> Result<R> {
        // A clone, so `paint` may call back into this surface without a borrow panic.
        let target = self.d2d.target.borrow().clone();
        // SAFETY: `area` and the state block outlive the calls. `hdc` is a handle, not a pointer:
        // Windows looks it up and refuses a bad one.
        unsafe {
            target.BindDC(hdc, area)?;
            target.SetDpi(self.dpi.get(), self.dpi.get());
            target.BeginDraw();
            // The target remembers the transform and antialiasing of the last frame.
            target.RestoreDrawingState(&self.d2d.default_state);
        }
        let open = OpenFrame(&target);
        let painted = paint(&Frame { target: &target });
        match open.end() {
            // Goes first: an error from `paint` may only be a result of the loss.
            Err(e) if is_lost(&e) => Err(e),
            ended => painted.and_then(|value| ended.map(|()| value)),
        }
    }
}

/// Keeps its value alive when the process is exiting.
///
/// The thread locals of the main thread are dropped after Windows has stopped all other threads.
/// Releasing Direct2D or Direct3D that late crashes the process, and Windows takes the memory back anyway.
pub(crate) struct LeakOnExit<T>(ManuallyDrop<T>);

impl<T> LeakOnExit<T> {
    pub(crate) fn new(value: T) -> Self {
        Self(ManuallyDrop::new(value))
    }
}

impl<T> Deref for LeakOnExit<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> Drop for LeakOnExit<T> {
    fn drop(&mut self) {
        // Documented, but in no SDK header, so the `windows` crate does not have it.
        // SAFETY: takes nothing and returns a BOOLEAN, which is one byte.
        #[link(name = "ntdll")]
        unsafe extern "system" {
            safe fn RtlDllShutdownInProgress() -> u8;
        }
        if RtlDllShutdownInProgress() == 0 {
            // SAFETY: the value is dropped only here, and nothing can use it after `drop`.
            unsafe { ManuallyDrop::drop(&mut self.0) };
        }
    }
}

/// Ends the frame even when painting panics: a target left open refuses every later frame.
struct OpenFrame<'a>(&'a ID2D1DCRenderTarget);

impl OpenFrame<'_> {
    fn end(self) -> Result<()> {
        // SAFETY: both arguments are optional. `drop` is skipped, so the frame ends once.
        unsafe { ManuallyDrop::new(self).0.EndDraw(None, None) }
    }
}

impl Drop for OpenFrame<'_> {
    fn drop(&mut self) {
        // SAFETY: both arguments are optional.
        let _ = unsafe { self.0.EndDraw(None, None) };
    }
}

fn create_target(factory: &ID2D1Factory, alpha: D2D1_ALPHA_MODE) -> Result<ID2D1DCRenderTarget> {
    let properties = D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: alpha,
        },
        ..Default::default()
    };
    // SAFETY: `properties` outlives the call.
    unsafe { factory.CreateDCRenderTarget(&properties) }
}

fn is_lost(error: &Error) -> bool {
    error.code() == D2DERR_RECREATE_TARGET
}

/// `SetDpi` reports no error: it turns 0 into 96, ignores a negative DPI and keeps infinity.
pub(crate) fn check_dpi(dpi: f32) -> Result<()> {
    if dpi.is_finite() && dpi > 0.0 {
        Ok(())
    } else {
        Err(E_INVALIDARG.into())
    }
}

impl Frame<'_> {
    /// Borrows the render target as `ID2D1DCRenderTarget` from your own bindings, such as the
    /// `windows` crate. Any other interface fails to build.
    pub fn as_interface<T: Interface>(&self) -> &T {
        self.target.as_interface()
    }
}
