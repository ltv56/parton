use std::ffi::c_void;

use windows::Win32::Foundation::{E_INVALIDARG, RECT};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_IGNORE, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::HDC;
use windows_core::{Interface, Result};

/// Draws opaque frames with Direct2D on the CPU.
///
/// The default Direct2D mode loads the graphics driver into the process, which costs far more
/// memory than a small window needs.
pub struct Surface {
    target: ID2D1DCRenderTarget,
}

/// One frame being drawn. It ends when the paint closure returns.
pub struct Frame<'a> {
    target: &'a ID2D1DCRenderTarget,
}

impl Surface {
    /// `dpi` is the DPI of the window, 96 at 100% scaling.
    pub fn new(dpi: f32) -> Result<Self> {
        check_dpi(dpi)?;
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: dpi,
            dpiY: dpi,
            ..Default::default()
        };
        let target = unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            factory.CreateDCRenderTarget(&properties)?
        };
        Ok(Self { target })
    }

    /// Call it when the window gets `WM_DPICHANGED`, then repaint. A refused DPI changes nothing.
    pub fn set_dpi(&self, dpi: f32) -> Result<()> {
        check_dpi(dpi)?;
        unsafe { self.target.SetDpi(dpi, dpi) };
        Ok(())
    }

    /// Draws one frame on `hdc`, an `HDC` such as the one `BeginPaint` returns.
    ///
    /// `width` and `height` are in pixels. `paint` draws in units of 1/96 inch. If it fails, its
    /// error is returned and the surface can still draw the next frame.
    pub fn draw<R>(
        &self,
        hdc: *mut c_void,
        width: u32,
        height: u32,
        paint: impl FnOnce(&Frame) -> Result<R>,
    ) -> Result<R> {
        let area = RECT {
            left: 0,
            top: 0,
            right: i32::try_from(width).map_err(|_| E_INVALIDARG)?,
            bottom: i32::try_from(height).map_err(|_| E_INVALIDARG)?,
        };
        unsafe {
            self.target.BindDC(HDC(hdc), &area)?;
            self.target.BeginDraw();
        }
        let painted = paint(&Frame {
            target: &self.target,
        });
        // Always ended: a target left open refuses every later frame.
        let ended = unsafe { self.target.EndDraw(None, None) };
        let value = painted?;
        ended?;
        Ok(value)
    }
}

/// `SetDpi` reports no error: it turns 0 into 96, ignores a negative DPI and keeps infinity.
fn check_dpi(dpi: f32) -> Result<()> {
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
