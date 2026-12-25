//! Which part of the frame has something to draw. No Windows here.

/// Where one shape of an effect can be seen, in units of 1/96 inch from the top left corner of the
/// frame.
///
/// The effect runs only in tiles that a shape reaches, and only for the shapes that reach them. A reach
/// that is too short cuts the shape off along the sides of a tile. One that is too long costs time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shape {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    /// How far from this box anything of the shape can be seen, or changes another shape. For a circle,
    /// an empty box in its middle and a reach that includes the radius saves tiles at the corners.
    pub reach: f32,
    /// The same for the soft part of the shape, such as its shadow. None when it has no such part.
    pub soft_reach: Option<f32>,
}

/// An effect gets the shapes as the bits of a number.
pub(super) const MAX_SHAPES: usize = 32;

/// The side of a tile in pixels.
pub(super) const TILE: u32 = 16;

/// A place in pixels, and a bit for every shape that reaches it, or whose soft part does.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Tile {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) shapes: u32,
    pub(super) soft: u32,
}

/// The tiles that at least one shape reaches. `scale` is the size of a unit in pixels.
pub(super) fn tiles(size: (u32, u32), scale: f32, shapes: &[Shape]) -> Vec<Tile> {
    let (columns, rows) = (size.0.div_ceil(TILE), size.1.div_ceil(TILE));
    let mut reached = vec![(0_u32, 0_u32); columns as usize * rows as usize];
    for (bit, shape) in shapes.iter().enumerate() {
        // one pixel more, for the smooth edge
        let pixels = |reach: f32| reach * scale + 1.0;
        // no distance is less than 0
        let (reach, soft) = (pixels(shape.reach), shape.soft_reach.map_or(-1.0, pixels));
        let furthest = reach.max(soft);
        let across = Side::new(shape.left * scale, shape.right * scale);
        let down = Side::new(shape.top * scale, shape.bottom * scale);
        for row in down.tiles(furthest, rows) {
            let far = down.gap(row);
            for column in across.tiles(furthest, columns) {
                let distance = across.gap(column).hypot(far);
                let tile = &mut reached[(row * columns + column) as usize];
                tile.0 |= u32::from(distance <= reach) << bit;
                tile.1 |= u32::from(distance <= soft) << bit;
            }
        }
    }
    let tiles = reached.into_iter().zip(0..);
    tiles
        .filter(|&((shapes, soft), _)| shapes | soft != 0)
        .map(|((shapes, soft), index)| Tile {
            x: (index % columns * TILE) as f32,
            y: (index / columns * TILE) as f32,
            shapes,
            soft,
        })
        .collect()
}

/// One side of a box, in pixels.
struct Side {
    start: f32,
    end: f32,
}

impl Side {
    fn new(a: f32, b: f32) -> Self {
        Self {
            start: a.min(b),
            end: a.max(b),
        }
    }

    /// The tiles near enough to look at.
    fn tiles(&self, reach: f32, count: u32) -> std::ops::Range<u32> {
        // a float that does not fit becomes the nearest number that does
        let tile = |place: f32| (place / TILE as f32).floor() as u32;
        tile(self.start - reach)..tile(self.end + reach).saturating_add(1).min(count)
    }

    /// The distance to the nearest place in a tile, 0 inside.
    fn gap(&self, tile: u32) -> f32 {
        let start = (tile * TILE) as f32;
        (self.start - start - TILE as f32)
            .max(start - self.end)
            .max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dot(x: f32, y: f32, reach: f32) -> Shape {
        Shape {
            left: x,
            top: y,
            right: x,
            bottom: y,
            reach,
            soft_reach: None,
        }
    }

    #[test]
    fn only_tiles_near_a_shape_are_there() {
        // reaches from 26 to 38 with the extra pixel: over the side of a tile, but not to a corner
        let one = tiles((64, 64), 1.0, &[dot(32.0, 8.0, 5.0)]);
        let want = [16.0, 32.0].map(|x| Tile {
            x,
            y: 0.0,
            shapes: 1,
            soft: 0,
        });
        assert_eq!(one, want);
        // near a corner, but the reach is round
        let corner = tiles((32, 32), 1.0, &[dot(11.5, 11.5, 4.5)]);
        assert_eq!(corner.len(), 3);
        // the same at 200%
        assert_eq!(tiles((64, 64), 2.0, &[dot(16.0, 4.0, 2.5)]), want);
        assert_eq!(tiles((64, 64), 1.0, &[]), []);
    }

    #[test]
    fn the_soft_part_has_a_reach_of_its_own() {
        let shape = Shape {
            soft_reach: Some(20.0),
            ..dot(8.0, 8.0, 5.0)
        };
        let two = [dot(40.0, 8.0, 5.0), shape];
        let tiles = tiles((64, 16), 1.0, &two);
        let seen: Vec<_> = tiles.iter().map(|tile| (tile.shapes, tile.soft)).collect();
        assert_eq!(seen, [(0b10, 0b10), (0, 0b10), (0b01, 0)]);
    }

    #[test]
    fn a_shape_outside_the_frame_has_no_tiles() {
        for (x, y) in [
            (-50.0, 8.0),
            (8.0, -50.0),
            (90.0, 8.0),
            (8.0, 90.0),
            (f32::MAX, 0.0),
        ] {
            assert_eq!(tiles((40, 40), 1.0, &[dot(x, y, 10.0)]), [], "{x} {y}");
        }
        // over an edge it has some, also in the last tile, which is not whole
        assert_eq!(tiles((40, 40), 1.0, &[dot(-5.0, 45.0, 10.0)]).len(), 1);
        assert_eq!(tiles((40, 40), 1.0, &[dot(20.0, 20.0, f32::MAX)]).len(), 9);
    }

    /// Every pixel that a shape reaches is in a tile that knows the shape.
    #[test]
    fn nothing_is_cut_off() {
        let mut seed = 7_u32;
        let mut random = |limit: f32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as f32 / 65_536.0 * limit
        };
        for _ in 0..300 {
            let (width, height) = (1 + random(150.0) as u32, 1 + random(90.0) as u32);
            let scale = 1.0 + random(1.5);
            let shapes: Vec<Shape> = (0..1 + random(31.0) as usize)
                .map(|_| Shape {
                    left: random(170.0) - 10.0,
                    top: random(110.0) - 10.0,
                    right: random(170.0) - 10.0,
                    bottom: random(110.0) - 10.0,
                    reach: random(25.0),
                    soft_reach: Some(random(40.0)),
                })
                .collect();
            let tiles = tiles((width, height), scale, &shapes);
            for (y, x) in (0..height).flat_map(|y| (0..width).map(move |x| (y, x))) {
                let near = |tile: &&Tile| {
                    tile.x as u32 == x / TILE * TILE && tile.y as u32 == y / TILE * TILE
                };
                let known = tiles.iter().find(near);
                let (shapes_here, soft_here) =
                    known.map_or((0, 0), |tile| (tile.shapes, tile.soft));
                let (x, y) = ((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale);
                for (bit, shape) in shapes.iter().enumerate() {
                    let across =
                        x - x.clamp(shape.left.min(shape.right), shape.left.max(shape.right));
                    let down =
                        y - y.clamp(shape.top.min(shape.bottom), shape.top.max(shape.bottom));
                    let distance = across.hypot(down);
                    if distance <= shape.reach {
                        assert!(shapes_here & 1 << bit != 0, "{x} {y} {shape:?}");
                    }
                    if distance <= shape.soft_reach.unwrap() {
                        assert!(soft_here & 1 << bit != 0, "{x} {y} {shape:?}");
                    }
                }
            }
        }
    }
}
