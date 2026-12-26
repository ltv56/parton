use std::cell::RefCell;
use std::rc::Rc;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_BITMAP_PROPERTIES, ID2D1DCRenderTarget,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::Result;

use crate::Color;

/// What a shape throws on what is behind it. Sizes are in units of 1/96 inch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub color: Color,
    /// How far below the shape it is.
    pub down: f32,
    /// How soft it is, as in CSS. 0 for a hard edge, 100 at most.
    pub blur: f32,
}

/// How far they go past the shape at most.
pub(crate) fn reach(shadows: &[Shadow]) -> f32 {
    let one = |shadow: &Shadow| {
        // one more, for the pixels at the edge
        bell(shadow.blur.clamp(0.0, 100.0)) * 3.0 + shadow.down.abs() + 1.0
    };
    shadows.iter().map(one).fold(0.0, f32::max)
}

/// Shadows that were worked out before. Only their corners differ, so cards of any size share one.
#[derive(Default)]
pub(crate) struct Shadows(RefCell<Vec<(Key, Rc<Mask>)>>);

#[derive(Clone, Copy, PartialEq)]
struct Key {
    /// The size of the shape in pixels.
    size: (u32, u32),
    radius: f32,
    blur: f32,
    color: Color,
}

/// A picture of the shadow.
struct Mask {
    /// How far it goes past the shape on every side.
    margin: u32,
    size: (u32, u32),
    /// Blue, green, red and alpha, the colours already multiplied by the alpha.
    pixels: Vec<[u8; 4]>,
}

/// More shadows than this are not kept. A window has a few, and a knob that gets wider has one for each width.
const KEPT: usize = 40;

/// A part along one side: where it is in the mask, and where it goes.
type Part = [(f32, f32); 2];

impl Shadows {
    /// Draws the shadow of a rounded rectangle, but not what is right behind its middle.
    pub(crate) fn draw(
        &self,
        target: &ID2D1DCRenderTarget,
        shape: D2D_RECT_F,
        radius: f32,
        shadow: Shadow,
    ) -> Result<()> {
        let scale = scale(target);
        let pixels = |units: f32| (units * scale).round() as i32;
        let (left, top) = (pixels(shape.left), pixels(shape.top + shadow.down));
        let width = pixels(shape.right) - pixels(shape.left);
        let height = pixels(shape.bottom) - pixels(shape.top);
        if shadow.color.alpha <= 0.0 || width <= 0 || height <= 0 {
            return Ok(());
        }
        let radius = (radius * scale)
            .max(0.0)
            .min(width.min(height) as f32 / 2.0);
        let blur = shadow.blur.clamp(0.0, 100.0) * scale;
        let (width, height) = (width as u32, height as u32);
        let limit = smallest(radius, blur);
        let mask = self.mask(Key {
            size: (width.min(limit), height.min(limit)),
            radius,
            blur,
            color: shadow.color,
        });
        let margin = mask.margin as i32;
        let across = parts(left - margin, width + 2 * mask.margin, mask.size.0, scale);
        let down = parts(top - margin, height + 2 * mask.margin, mask.size.1, scale);
        let size = D2D_SIZE_U {
            width: mask.size.0,
            height: mask.size.1,
        };
        let format = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0 * scale,
            dpiY: 96.0 * scale,
        };
        // SAFETY: the bitmap is as large as `size` says, everything outlives the calls, and the frame is open.
        unsafe {
            let from = Some(mask.pixels.as_ptr().cast());
            let bitmap = target.CreateBitmap(size, from, 4 * mask.size.0, &format)?;
            for (y, [from_y, to_y]) in down.iter().enumerate() {
                for (x, [from_x, to_x]) in across.iter().enumerate() {
                    let middle = |at, parts: &[Part]| at == 1 && parts.len() == 3;
                    if middle(x, &across) && middle(y, &down) {
                        continue;
                    }
                    // Filling a mask instead takes 2.5 MiB more.
                    target.DrawBitmap(
                        &bitmap,
                        Some(&area(*to_x, *to_y)),
                        1.0,
                        D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                        Some(&area(*from_x, *from_y)),
                    );
                }
            }
        }
        Ok(())
    }

    fn mask(&self, key: Key) -> Rc<Mask> {
        let mut kept = self.0.borrow_mut();
        if let Some((_, mask)) = kept.iter().find(|(known, _)| *known == key) {
            return mask.clone();
        }
        if kept.len() == KEPT {
            kept.clear();
        }
        let mask = Rc::new(Mask::new(key));
        kept.push((key, mask.clone()));
        mask
    }
}

impl Mask {
    /// A bell curve can be applied to the columns and then to the rows. Along a row the shape is one piece
    /// from left to right, so there the result is known without adding up pixels.
    fn new(key: Key) -> Self {
        let Key {
            size,
            radius,
            blur,
            color,
        } = key;
        let (width, height) = (size.0 as usize, size.1 as usize);
        let bell = bell(blur);
        let margin = margin(blur);
        let reach = margin as usize;
        let (full_width, full_height) = (width + 2 * reach, height + 2 * reach);
        // Left and right are the same, and so are top and bottom.
        let (half_width, half_height) = (full_width.div_ceil(2), full_height.div_ceil(2));

        let mut rows = Vec::with_capacity(half_width * height);
        for y in 0..height {
            let from_edge = (y.min(height - 1 - y)) as f32 + 0.5;
            let up = (radius - from_edge).max(0.0);
            let start = radius - (radius * radius - up * up).sqrt();
            let end = width as f32 - start;
            rows.extend((0..half_width).map(|x| {
                let x = x as f32 + 0.5 - reach as f32;
                below((x - start) / bell) - below((x - end) / bell)
            }));
        }
        let weights: Vec<_> = (0..=2 * reach)
            .map(|at| at as f32 - reach as f32)
            .map(|away| below((away + 0.5) / bell) - below((away - 0.5) / bell))
            .collect();

        let mut pixels = vec![[0; 4]; full_width * full_height];
        for y in 0..half_height {
            // the rows of the shape that reach this one
            let (from, to) = (y.saturating_sub(2 * reach), (y + 1).min(height));
            for x in 0..half_width {
                let sum: f32 = (from..to)
                    .map(|row| rows[row * half_width + x] * weights[row + 2 * reach - y])
                    .sum();
                let part = |of: f32| (of * color.alpha * sum * 255.0).round() as u8;
                let pixel = [
                    part(color.blue),
                    part(color.green),
                    part(color.red),
                    part(1.0),
                ];
                for y in [y, full_height - 1 - y] {
                    pixels[y * full_width + x] = pixel;
                    pixels[y * full_width + full_width - 1 - x] = pixel;
                }
            }
        }
        Self {
            margin,
            size: (full_width as u32, full_height as u32),
            pixels,
        }
    }
}

/// The width of the bell curve. CSS calls twice as much the blur.
fn bell(blur: f32) -> f32 {
    (blur / 2.0).max(0.01)
}

/// Further out there is less than half a percent of the shadow.
fn margin(blur: f32) -> u32 {
    (bell(blur) * 3.0).ceil() as u32
}

/// In a side that is longer, everything between the two corners looks the same.
fn smallest(radius: f32, blur: f32) -> u32 {
    2 * (radius.ceil() as u32 + margin(blur)) + 1
}

/// How much of a bell curve is below `x`: 0 far to the left, 1 far to the right.
/// Abramowitz and Stegun, 7.1.27. It is off by 0.00025 at most.
fn below(x: f32) -> f32 {
    let z = x.abs() / std::f32::consts::SQRT_2;
    let sum = 1.0 + z * (0.278393 + z * (0.230389 + z * (0.000972 + z * 0.078108)));
    let outside = 0.5 / sum.powi(4);
    if x < 0.0 { outside } else { 1.0 - outside }
}

/// The mask as it is when it is as long as the shadow. If not, the pixel in its middle is stretched.
fn parts(start: i32, length: u32, mask: u32, scale: f32) -> Vec<Part> {
    let start = start as f32 / scale;
    let units = |pixels: u32| pixels as f32 / scale;
    if length == mask {
        return vec![[(0.0, units(mask)), (start, start + units(length))]];
    }
    let corner = mask / 2;
    let (end, mask_end) = (length - corner, mask - corner);
    vec![
        [(0.0, units(corner)), (start, start + units(corner))],
        [
            (units(corner), units(mask_end)),
            (start + units(corner), start + units(end)),
        ],
        [
            (units(mask_end), units(mask)),
            (start + units(end), start + units(length)),
        ],
    ]
}

fn area((left, right): (f32, f32), (top, bottom): (f32, f32)) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

/// How many pixels a unit of 1/96 inch has.
pub(crate) fn scale(target: &ID2D1DCRenderTarget) -> f32 {
    let (mut dpi, mut same) = (96.0, 96.0);
    // SAFETY: both places outlive the call.
    unsafe { target.GetDpi(&mut dpi, &mut same) };
    dpi / 96.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: Color = Color::rgb(0);

    /// The same shadow added up the slow way, from many small squares.
    fn slowly(key: Key, x: f32, y: f32) -> f32 {
        const STEPS: i32 = 4;
        let bell = bell(key.blur);
        let (width, height) = (key.size.0 as f32, key.size.1 as f32);
        let mut sum = 0.0;
        for row in 0..key.size.1 as i32 * STEPS {
            for column in 0..key.size.0 as i32 * STEPS {
                let at = |step: i32| (step as f32 + 0.5) / STEPS as f32;
                let (px, py) = (at(column), at(row));
                let out = |place: f32, side: f32| {
                    (key.radius - place)
                        .max(place - (side - key.radius))
                        .max(0.0)
                };
                if out(px, width).hypot(out(py, height)) <= key.radius {
                    let away = (px - x).powi(2) + (py - y).powi(2);
                    sum += (-away / (2.0 * bell * bell)).exp();
                }
            }
        }
        sum / (std::f32::consts::TAU * bell * bell * (STEPS * STEPS) as f32)
    }

    #[test]
    fn it_is_what_the_blur_of_the_shape_gives() {
        for (size, radius, blur) in [
            ((40, 30), 10.0, 8.0),
            ((21, 50), 6.0, 14.0),
            ((9, 9), 4.5, 5.0),
        ] {
            let key = Key {
                size,
                radius,
                blur,
                color: BLACK,
            };
            let mask = Mask::new(key);
            for (at, [.., strength]) in mask.pixels.iter().enumerate().step_by(7) {
                let (x, y) = (at as u32 % mask.size.0, at as u32 / mask.size.0);
                let place = |at: u32| at as f32 + 0.5 - mask.margin as f32;
                let wanted = 255.0 * slowly(key, place(x), place(y));
                let off = (wanted - f32::from(*strength)).abs();
                assert!(off < 2.0, "{size:?} at {x} {y}: {strength}, not {wanted}");
            }
        }
    }

    #[test]
    fn between_the_corners_it_stays_the_same() {
        let (radius, blur) = (16.0, 20.0);
        let side = smallest(radius, blur);
        let small = Mask::new(Key {
            size: (side, side),
            radius,
            blur,
            color: BLACK,
        });
        let large = Mask::new(Key {
            size: (side + 60, side),
            radius,
            blur,
            color: BLACK,
        });
        let row = |mask: &Mask, y: u32| {
            let start = (y * mask.size.0) as usize;
            mask.pixels[start..start + mask.size.0 as usize].to_vec()
        };
        for y in 0..small.size.1 {
            let (short, long) = (row(&small, y), row(&large, y));
            let half = short.len() / 2;
            let mut stretched = short[..half].to_vec();
            stretched.extend([short[half]; 61]);
            stretched.extend(&short[half + 1..]);
            let off = stretched
                .iter()
                .zip(&long)
                .map(|(a, b)| a[3].abs_diff(b[3]))
                .max();
            assert!(off <= Some(1), "row {y}: {off:?}");
        }
    }
}
