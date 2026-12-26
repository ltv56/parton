use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use windows::core::Result;

use crate::decode::decode;

/// An app shows the same image in one or two sizes. More than this only pile up while the user resizes the window.
const KEPT: usize = 4;

/// Pixels for a [`Picture`](crate::Picture).
///
/// A clone is the same image and takes no more memory. It can be made on another thread.
#[derive(Clone)]
pub struct Image(Arc<Inner>);

struct Inner {
    width: u32,
    height: u32,
    pixels: Pixels,
    /// To make it smaller takes a lot longer than to draw it.
    scaled: Mutex<Vec<(Key, Pixels)>>,
}

/// Blue, green, red and how solid it is, with the colours multiplied by the last one. As Direct2D wants it.
pub(crate) type Pixels = Arc<Vec<u8>>;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    from: Part,
    size: (u32, u32),
}

/// A part of an image, in its pixels. It can begin and end in the middle of one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Part {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl Image {
    /// From rows of pixels with a byte each for red, green, blue and alpha. The colours are not multiplied by alpha,
    /// as in a PNG file.
    ///
    /// # Panics
    ///
    /// When `pixels` does not have `width * height * 4` bytes.
    pub fn from_rgba(width: u32, height: u32, pixels: &[u8]) -> Self {
        let bytes = u64::from(width) * u64::from(height) * 4;
        assert_eq!(pixels.len() as u64, bytes, "the size of the image is wrong");
        let premultiplied = pixels.as_chunks::<4>().0.iter().flat_map(|pixel| {
            let alpha = u32::from(pixel[3]);
            let of = |color: u8| ((u32::from(color) * alpha + 127) / 255) as u8;
            [of(pixel[2]), of(pixel[1]), of(pixel[0]), pixel[3]]
        });
        Self::new(width, height, premultiplied.collect())
    }

    /// From the bytes of a PNG, a JPEG or any other file that Windows can read. It may take a while for a large photo,
    /// so think of another thread.
    ///
    /// No side gets longer than `largest` pixels. An image takes 4 bytes for each pixel, so a photo from a phone takes
    /// about 50 MB when it stays as large as it is.
    pub fn read(bytes: &[u8], largest: u32) -> Result<Self> {
        let (width, height, pixels) = decode(bytes, largest)?;
        Ok(Self::new(width, height, pixels))
    }

    fn new(width: u32, height: u32, pixels: Vec<u8>) -> Self {
        Self(Arc::new(Inner {
            width,
            height,
            pixels: Arc::new(pixels),
            scaled: Mutex::default(),
        }))
    }

    /// The width and the height in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.0.width, self.0.height)
    }

    /// This part of it, in another size.
    pub(crate) fn scaled(&self, from: Part, size: (u32, u32)) -> Pixels {
        let whole = Part {
            left: 0.0,
            top: 0.0,
            width: self.0.width as f32,
            height: self.0.height as f32,
        };
        if from == whole && size == self.size() {
            return self.0.pixels.clone();
        }
        let key = Key { from, size };
        let mut kept = self.0.scaled.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, pixels)) = kept.iter().find(|(known, _)| *known == key) {
            return pixels.clone();
        }
        if kept.len() == KEPT {
            kept.clear();
        }
        let pixels = scale(&self.0.pixels, self.size(), from, size);
        kept.push((key, pixels.clone()));
        pixels
    }
}

/// The same pixels, not only equal ones.
impl PartialEq for Image {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for Image {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Image({} x {})", self.0.width, self.0.height)
    }
}

/// Where a new pixel comes from: the first old one, and how much of it and the next ones to take.
type Mix = (usize, Vec<f32>);

/// The nearer an old pixel is, the more it counts. To make something smaller, all of the pixels below the new one
/// count, or thin lines would come and go.
fn mixes(start: f32, length: f32, old: u32, new: u32) -> Vec<Mix> {
    let step = length / new as f32;
    let reach = step.max(1.0);
    let mix = |at| {
        let middle = start + (at as f32 + 0.5) * step;
        let first = (middle - reach).floor().clamp(0.0, (old - 1) as f32) as usize;
        let last = (middle + reach)
            .ceil()
            .clamp(first as f32 + 1.0, old as f32) as usize;
        let near = |old: usize| (1.0 - (old as f32 + 0.5 - middle).abs() / reach).max(0.0);
        let parts: Vec<_> = (first..last).map(near).collect();
        let all: f32 = parts.iter().sum();
        (first, parts.iter().map(|part| part / all).collect())
    };
    (0..new).map(mix).collect()
}

fn scale(pixels: &[u8], (width, height): (u32, u32), from: Part, size: (u32, u32)) -> Pixels {
    let across = mixes(from.left, from.width, width, size.0);
    let down = mixes(from.top, from.height, height, size.1);
    let stride = width as usize * 4;
    let mut row = vec![0.0; stride];
    let mut scaled = Vec::with_capacity(size.0 as usize * size.1 as usize * 4);
    for (first, parts) in &down {
        row.fill(0.0);
        let rows = pixels[first * stride..].chunks_exact(stride);
        for (old, part) in rows.zip(parts) {
            for (sum, byte) in row.iter_mut().zip(old) {
                *sum += part * f32::from(*byte);
            }
        }
        for (first, parts) in &across {
            let mut sums = [0.0; 4];
            for (old, part) in row[first * 4..].as_chunks::<4>().0.iter().zip(parts) {
                for (sum, value) in sums.iter_mut().zip(old) {
                    *sum += part * value;
                }
            }
            scaled.extend(sums.map(|sum: f32| sum.round() as u8));
        }
    }
    scaled.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: fn(u32, u32) -> Part = |width, height| Part {
        left: 0.0,
        top: 0.0,
        width: width as f32,
        height: height as f32,
    };

    /// All four bytes of a pixel are the same.
    fn grey(width: u32, height: u32, of: impl Fn(u32, u32) -> u8) -> Image {
        let all = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        let pixels = all.flat_map(|(x, y)| [of(x, y); 4]).collect();
        Image::new(width, height, pixels)
    }

    #[test]
    fn colours_are_multiplied_and_turned_around() {
        let image = Image::from_rgba(2, 1, &[255, 100, 0, 255, 200, 100, 50, 128]);
        assert_eq!(*image.0.pixels, [0, 100, 255, 255, 25, 50, 100, 128]);
    }

    #[test]
    fn the_same_size_is_the_same_memory() {
        let image = grey(3, 2, |x, y| (x + y) as u8);
        assert!(Arc::ptr_eq(
            &image.scaled(WHOLE(3, 2), (3, 2)),
            &image.0.pixels
        ));
        let small = image.scaled(WHOLE(3, 2), (2, 1));
        assert!(Arc::ptr_eq(&image.scaled(WHOLE(3, 2), (2, 1)), &small));
    }

    #[test]
    fn thin_lines_get_grey_and_not_lost() {
        // every fourth column is white
        let image = grey(400, 8, |x, _| if x % 4 == 0 { 255 } else { 0 });
        let small = image.scaled(WHOLE(400, 8), (50, 1));
        for pixel in small.chunks(4).skip(1).take(48) {
            assert!((60..=68).contains(&pixel[0]), "{pixel:?}");
        }
    }

    #[test]
    fn one_colour_stays_what_it_is() {
        let image = grey(37, 53, |_, _| 201);
        for size in [(1, 1), (5, 90), (100, 3), (36, 52)] {
            let scaled = image.scaled(WHOLE(37, 53), size);
            assert_eq!(scaled.len() as u32, size.0 * size.1 * 4);
            assert!(scaled.iter().all(|byte| *byte == 201), "{size:?}");
        }
    }

    #[test]
    fn a_part_of_it_only_has_that_part() {
        let image = grey(100, 10, |x, _| if x < 50 { 0 } else { 255 });
        let right = Part {
            left: 60.0,
            ..WHOLE(40, 10)
        };
        let scaled = image.scaled(right, (10, 10));
        assert!(scaled.iter().all(|byte| *byte == 255));
    }

    #[test]
    fn it_does_not_keep_all_sizes() {
        let image = grey(50, 50, |_, _| 1);
        for size in 1..40 {
            image.scaled(WHOLE(50, 50), (size, size));
        }
        assert!(image.0.scaled.lock().unwrap().len() <= KEPT);
    }
}
