use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_BRUSH_PROPERTIES, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
    D2D1_BITMAP_PROPERTIES, D2D1_BRUSH_PROPERTIES, D2D1_EXTEND_MODE_CLAMP, D2D1_ROUNDED_RECT,
    ID2D1DCRenderTarget,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::Result;

use crate::image::Part;
use crate::shadow::scale;
use crate::{Area, Image};

/// Larger than any screen. A mistake in a size should not take all the memory.
const LARGEST: f32 = 16384.0;

/// Shows an [`Image`]: a photo, the icon of an app, a face.
///
/// All of the image can be seen, in the middle of its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub(crate) image: Image,
    pub(crate) size: (f32, f32),
    pub(crate) name: String,
    crop: bool,
    radius: f32,
}

impl Picture {
    /// `width` and `height` are the place that it gets, in units of 1/96 inch.
    pub fn new(image: &Image, width: f32, height: f32) -> Self {
        Self {
            image: image.clone(),
            size: (width, height),
            name: String::new(),
            crop: false,
            radius: 0.0,
        }
    }

    /// What a screen reader says about it. Without a name it skips the picture, which is right when the text next to
    /// it says the same.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Fills all of its place. What sticks out on two sides is cut off.
    pub fn crop(mut self) -> Self {
        self.crop = true;
        self
    }

    /// With round corners. With half of its width it is a circle.
    pub fn round(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub(crate) fn draw(&self, area: Area, target: &ID2D1DCRenderTarget) -> Result<()> {
        let scale = scale(target);
        let Some((from, size)) = self.fit(area, scale) else {
            return Ok(());
        };
        let pixels = self.image.scaled(from, size);
        let (width, height) = (size.0 as f32 / scale, size.1 as f32 / scale);
        // On whole pixels, so it is as sharp as it can be.
        let edge =
            |from: f32, to: f32, length: f32| ((from + to - length) / 2.0 * scale).round() / scale;
        let left = edge(area.left, area.right, width);
        let top = edge(area.top, area.bottom, height);
        let radius = self.radius.clamp(0.0, width.min(height) / 2.0);
        let shape = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left,
                top,
                right: left + width,
                bottom: top + height,
            },
            radiusX: radius,
            radiusY: radius,
        };
        let format = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0 * scale,
            dpiY: 96.0 * scale,
        };
        let fill = D2D1_BITMAP_BRUSH_PROPERTIES {
            extendModeX: D2D1_EXTEND_MODE_CLAMP,
            extendModeY: D2D1_EXTEND_MODE_CLAMP,
            interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
        };
        let place = D2D1_BRUSH_PROPERTIES {
            opacity: 1.0,
            transform: Matrix3x2::translation(left, top),
        };
        let size = D2D_SIZE_U {
            width: size.0,
            height: size.1,
        };
        // SAFETY: `pixels` has 4 bytes for each pixel of `size`, everything outlives the calls, and the frame is open.
        unsafe {
            let from = Some(pixels.as_ptr().cast());
            let bitmap = target.CreateBitmap(size, from, 4 * size.width, &format)?;
            let brush = target.CreateBitmapBrush(&bitmap, Some(&fill), Some(&place))?;
            target.FillRoundedRectangle(&shape, &brush);
        }
        Ok(())
    }

    /// The part of the image to show, and how many pixels it gets on the screen. None when there is nothing to see.
    fn fit(&self, area: Area, scale: f32) -> Option<(Part, (u32, u32))> {
        let (width, height) = self.image.size();
        let (width, height) = (width as f32, height as f32);
        let room = |length: f32| (length * scale).round().clamp(0.0, LARGEST);
        let place = (room(area.right - area.left), room(area.bottom - area.top));
        if width == 0.0 || height == 0.0 || place.0 == 0.0 || place.1 == 0.0 {
            return None;
        }
        let (across, down) = (place.0 / width, place.1 / height);
        let (part, size) = if self.crop {
            let larger = across.max(down);
            ((place.0 / larger, place.1 / larger), place)
        } else {
            let smaller = across.min(down);
            ((width, height), (width * smaller, height * smaller))
        };
        let part = (part.0.min(width), part.1.min(height));
        let from = Part {
            left: (width - part.0) / 2.0,
            top: (height - part.1) / 2.0,
            width: part.0,
            height: part.1,
        };
        let pixels = |length: f32| length.round().max(1.0) as u32;
        Some((from, (pixels(size.0), pixels(size.1))))
    }
}
