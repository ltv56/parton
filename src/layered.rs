use std::ffi::c_void;
use std::ptr::null_mut;

use windows::Win32::Foundation::{COLORREF, E_FAIL, E_INVALIDARG, HWND, POINT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::D2D1_ALPHA_MODE_PREMULTIPLIED;
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC,
    CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows_core::{Error, Result};

use crate::{Frame, Surface};

/// Draws frames with see-through parts on a layered window, with Direct2D on the CPU.
///
/// The app creates the window with `WS_EX_LAYERED`, then shows and hides it. Such a window gets no
/// `WM_PAINT`: Windows keeps the last frame, so draw only when something changes. Clicks fall
/// through where the frame is fully transparent.
///
/// Windows refuses a window without that style, and one that used `SetLayeredWindowAttributes`: the
/// app has to clear the style and set it again first.
pub struct LayeredSurface {
    surface: Surface,
}

impl LayeredSurface {
    /// `dpi` is the DPI of the window, 96 at 100% scaling.
    pub fn new(dpi: f32) -> Result<Self> {
        Ok(Self {
            surface: Surface::with_alpha(dpi, D2D1_ALPHA_MODE_PREMULTIPLIED)?,
        })
    }

    /// Works as [`Surface::set_dpi`]. `WM_DPICHANGED` can arrive while [`draw`](Self::draw) is moving
    /// the window, so post yourself a message and draw again from there.
    ///
    /// Keep the centre of the window where it is when that frame has another size. Growing from an
    /// edge can put most of the window back on the old monitor, which changes the DPI again, forever.
    pub fn set_dpi(&self, dpi: f32) -> Result<()> {
        self.surface.set_dpi(dpi)
    }

    /// Draws one frame, then gives `hwnd` that picture, position and size in one step.
    ///
    /// `position` is on the screen. Both it and `size` are in pixels, and an empty size is refused.
    /// `opacity` fades the whole window: 255 shows the frame as painted, 0 hides it.
    /// `paint` works as in [`Surface::draw`], but every frame starts fully transparent. When
    /// anything fails, the window keeps its last frame and place.
    ///
    /// Moving to a monitor with another DPI can send `WM_DPICHANGED` before this returns.
    pub fn draw<R>(
        &self,
        hwnd: *mut c_void,
        position: (i32, i32),
        size: (u32, u32),
        opacity: u8,
        paint: impl FnMut(&Frame) -> Result<R>,
    ) -> Result<R> {
        let canvas = Canvas::new(size)?;
        let painted = self.paint(&canvas, paint)?;
        canvas.show(HWND(hwnd), position, opacity)?;
        Ok(painted)
    }

    /// Changes the opacity of the frame `hwnd` already shows, without drawing it again.
    pub fn set_opacity(hwnd: *mut c_void, opacity: u8) -> Result<()> {
        let blend = blend(opacity);
        // SAFETY: `blend` outlives the call. `hwnd` is a handle, not a pointer: Windows looks it up
        // and refuses a bad one.
        unsafe {
            UpdateLayeredWindow(
                HWND(hwnd),
                None,
                None,
                None,
                None,
                None,
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
        .map_err(failure)
    }

    pub(crate) fn paint<R>(
        &self,
        canvas: &Canvas,
        mut paint: impl FnMut(&Frame) -> Result<R>,
    ) -> Result<R> {
        let (width, height) = canvas.size;
        self.surface.draw(canvas.dc.0, width, height, |frame| {
            // The canvas is new, but a lost target may have left half a frame on it.
            // SAFETY: no colour means transparent black.
            unsafe { frame.as_interface::<ID2D1DCRenderTarget>().Clear(None) };
            paint(frame)
        })
    }
}

/// A memory bitmap with an alpha channel, made for one frame.
pub(crate) struct Canvas {
    pub(crate) dc: HDC,
    bitmap: HBITMAP,
    size: (u32, u32),
}

impl Canvas {
    pub(crate) fn new(size: (u32, u32)) -> Result<Self> {
        let pixels = |side| match i32::try_from(side) {
            Ok(side) if side > 0 => Ok(side),
            _ => Err(Error::from(E_INVALIDARG)),
        };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: pixels(size.0)?,
                // negative: the first row is the top one
                biHeight: -pixels(size.1)?,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: `info` is a plain 32-bit header, which has no colour table behind it, and it
        // outlives the call. The address of the pixels is not kept.
        unsafe {
            let mut canvas = Self {
                dc: CreateCompatibleDC(None),
                bitmap: HBITMAP::default(),
                size,
            };
            if canvas.dc.is_invalid() {
                return Err(failure(Error::from_thread()));
            }
            canvas.bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut null_mut(), None, 0)
                .map_err(failure)?;
            if SelectObject(canvas.dc, canvas.bitmap.into()).is_invalid() {
                return Err(failure(Error::from_thread()));
            }
            Ok(canvas)
        }
    }

    fn show(&self, hwnd: HWND, (x, y): (i32, i32), opacity: u8) -> Result<()> {
        let size = SIZE {
            cx: self.size.0 as i32,
            cy: self.size.1 as i32,
        };
        let blend = blend(opacity);
        // SAFETY: every reference outlives the call, and the bitmap in `self.dc` is `size` big.
        unsafe {
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&POINT { x, y }),
                Some(&size),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
        .map_err(failure)
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: the canvas owns both, and nothing uses them after `drop`.
        unsafe {
            // The DC goes first: a bitmap can't be deleted while a DC holds it.
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

/// Uses the alpha of every pixel, times `opacity`.
fn blend(opacity: u8) -> BLENDFUNCTION {
    BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: opacity,
        AlphaFormat: AC_SRC_ALPHA as u8,
    }
}

/// GDI can fail without saying why, which reads as an error whose code is success.
fn failure(error: Error) -> Error {
    if error.code().is_err() {
        error
    } else {
        E_FAIL.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::D2DERR_RECREATE_TARGET;
    use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
    use windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE;
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL, DWriteCreateFactory,
        IDWriteFactory,
    };
    use windows::Win32::Graphics::Gdi::{BITMAP, GdiFlush, GetObjectW};
    use windows::core::w;

    impl Canvas {
        /// Every pixel as 0xAARRGGBB, top row first.
        pub(crate) fn pixels(&self) -> Vec<u32> {
            let mut info = BITMAP::default();
            unsafe {
                let size = size_of::<BITMAP>() as i32;
                let read = GetObjectW(self.bitmap.into(), size, Some((&raw mut info).cast()));
                assert_eq!(read, size);
                let _ = GdiFlush();
                let count = (self.size.0 * self.size.1) as usize;
                std::slice::from_raw_parts(info.bmBits.cast::<u32>(), count).to_vec()
            }
        }

        fn pixel(&self, x: u32, y: u32) -> u32 {
            self.pixels()[(y * self.size.0 + x) as usize]
        }
    }

    fn fill(frame: &Frame, [left, top, right, bottom]: [f32; 4], alpha: f32) -> Result<()> {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        let area = D2D_RECT_F {
            left,
            top,
            right,
            bottom,
        };
        unsafe {
            let brush = target.CreateSolidColorBrush(&white(alpha), None)?;
            target.FillRectangle(&area, &brush);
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
        let surface = LayeredSurface::new(96.0).unwrap();
        let canvas = Canvas::new((40, 30)).unwrap();
        surface
            .paint(&canvas, |frame| {
                fill(frame, [10.0, 5.0, 20.0, 15.0], 1.0)?;
                fill(frame, [20.0, 5.0, 30.0, 15.0], 0.5)
            })
            .unwrap();

        assert_eq!((canvas.pixel(0, 0), canvas.pixel(39, 29)), (0, 0));
        assert_eq!((canvas.pixel(9, 5), canvas.pixel(10, 5)), (0, 0xFFFFFFFF));
        // premultiplied: half white is stored as half grey
        assert_eq!(canvas.pixel(25, 10), 0x80808080);
    }

    #[test]
    fn text_has_no_coloured_edges() {
        let surface = LayeredSurface::new(96.0).unwrap();
        let canvas = Canvas::new((200, 40)).unwrap();
        let format = unsafe {
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
            dwrite
                .CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    20.0,
                    w!(""),
                )
                .unwrap()
        };
        let area = D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: 200.0,
            bottom: 40.0,
        };
        surface
            .paint(&canvas, |frame| {
                let target: &ID2D1DCRenderTarget = frame.as_interface();
                unsafe {
                    target.DrawText(
                        &"William".encode_utf16().collect::<Vec<_>>(),
                        &format,
                        &area,
                        &target.CreateSolidColorBrush(&white(1.0), None)?,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
                Ok(())
            })
            .unwrap();

        let pixels = canvas.pixels();
        assert!(pixels.iter().any(|&p| p >> 24 > 0xC0), "no text drawn");
        for pixel in pixels {
            let [b, g, r, a] = pixel.to_le_bytes();
            assert_eq!([r, g, b], [a; 3], "{pixel:08x}");
        }
    }

    #[test]
    fn the_dpi_can_change_between_frames() {
        let surface = LayeredSurface::new(96.0).unwrap();
        for (dpi, inside, outside) in [(96.0, 19, 20), (144.0, 29, 30)] {
            surface.set_dpi(dpi).unwrap();
            let canvas = Canvas::new((40, 40)).unwrap();
            surface
                .paint(&canvas, |frame| fill(frame, [0.0, 0.0, 20.0, 20.0], 1.0))
                .unwrap();
            let edge = (canvas.pixel(inside, inside), canvas.pixel(outside, inside));
            assert_eq!(edge, (0xFFFFFFFF, 0), "{dpi}");
        }
    }

    #[test]
    fn a_frame_painted_again_starts_empty_and_see_through() {
        let surface = LayeredSurface::new(96.0).unwrap();
        let canvas = Canvas::new((20, 20)).unwrap();
        let mut runs = 0;
        surface
            .paint(&canvas, |frame| {
                runs += 1;
                if runs == 1 {
                    fill(frame, [0.0, 0.0, 10.0, 10.0], 1.0)?;
                    return Err(D2DERR_RECREATE_TARGET.into());
                }
                fill(frame, [10.0, 10.0, 20.0, 20.0], 0.5)
            })
            .unwrap();

        assert_eq!(runs, 2);
        assert_eq!((canvas.pixel(5, 5), canvas.pixel(15, 5)), (0, 0));
        assert_eq!(canvas.pixel(15, 15), 0x80808080);
    }
}
