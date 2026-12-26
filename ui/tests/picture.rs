//! Pictures: where they are, how sharp they are, and what is cut off.

use std::time::Instant;

use parton::{Frame, Surface};
use parton_ui::{Group, Image, Label, Picture, Theme, Ui};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const RED: u32 = 0xFF0000;
const BLUE: u32 = 0x0000FF;
const SIDE: u32 = 200;

/// The left half is red and the right half blue.
fn halves(width: u32, height: u32) -> Image {
    let all = (0..height).flat_map(|_| 0..width);
    let color = |x| {
        if x < width / 2 {
            [255, 0, 0, 255]
        } else {
            [0, 0, 255, 255]
        }
    };
    Image::from_rgba(width, height, &all.flat_map(color).collect::<Vec<_>>())
}

fn shown(picture: Picture) -> Ui<u32> {
    let now = Instant::now();
    let mut ui = Ui::new(Theme::dark());
    ui.set_size((SIDE as f32, SIDE as f32), now);
    ui.show(Group::row().with(picture), now);
    ui
}

fn drawn(ui: &Ui<u32>, scale: f32) -> Bitmap {
    let bitmap = Bitmap::new(SIDE, SIDE);
    let surface = Surface::new(96.0 * scale).unwrap();
    let draw = |frame: &Frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        unsafe { target.Clear(Some(&Default::default())) };
        ui.draw(frame, Instant::now())
    };
    bitmap.draw(&surface, draw).unwrap();
    bitmap
}

fn at(bitmap: &Bitmap, x: u32, y: u32) -> u32 {
    bitmap.pixel(x, y) & 0xFFFFFF
}

#[test]
fn all_of_it_is_in_the_middle_and_sharp() {
    for scale in [1.0, 1.25, 1.5] {
        // twice as wide as high
        let bitmap = drawn(&shown(Picture::new(&halves(80, 40), 80.0, 80.0)), scale);
        let side = (80.0 * scale) as u32;
        let (top, middle) = (side / 4, side / 2);
        assert_eq!(at(&bitmap, 5, top - 1), 0, "{scale}");
        assert_eq!(at(&bitmap, 0, top), RED, "{scale}");
        assert_eq!(at(&bitmap, side - 1, side - top - 1), BLUE, "{scale}");
        assert_eq!(at(&bitmap, 5, side - top), 0, "{scale}");
        assert_eq!(at(&bitmap, side, middle), 0, "{scale}");
    }
}

#[test]
fn a_cropped_one_fills_its_place() {
    let bitmap = drawn(
        &shown(Picture::new(&halves(80, 40), 60.0, 60.0).crop()),
        1.0,
    );
    for (x, y, color) in [
        (0, 0, RED),
        (59, 59, BLUE),
        (28, 0, RED),
        (31, 59, BLUE),
        (60, 30, 0),
    ] {
        assert_eq!(at(&bitmap, x, y), color, "{x} {y}");
    }
}

#[test]
fn a_cropped_one_keeps_its_shape() {
    // what sticks out on the left and on the right is white
    let row = (0..80).flat_map(|x| [if (20..60).contains(&x) { 0 } else { 255 }, 255, 255, 255]);
    let image = Image::from_rgba(80, 40, &row.collect::<Vec<u8>>().repeat(40));
    let bitmap = drawn(&shown(Picture::new(&image, 40.0, 40.0).crop()), 1.0);
    for x in 0..40 {
        assert_eq!(at(&bitmap, x, 20), 0x00FFFF, "{x}");
    }
}

#[test]
fn a_very_thin_one_can_be_cropped_too() {
    let bitmap = drawn(
        &shown(Picture::new(&halves(2, 30_000), 40.0, 40.0).crop()),
        1.0,
    );
    assert_eq!((at(&bitmap, 0, 0), at(&bitmap, 39, 39)), (RED, BLUE));
}

#[test]
fn a_round_one_has_no_corners() {
    let picture = Picture::new(&halves(40, 40), 40.0, 40.0).round(1000.0);
    let bitmap = drawn(&shown(picture), 1.0);
    for (x, y, color) in [
        (1, 1, 0),
        (38, 38, 0),
        (2, 20, RED),
        (37, 20, BLUE),
        (18, 1, RED),
    ] {
        assert_eq!(at(&bitmap, x, y), color, "{x} {y}");
    }
}

#[test]
fn nothing_is_drawn_when_there_is_nothing() {
    let nothing = Image::from_rgba(0, 0, &[]);
    for picture in [
        Picture::new(&nothing, 40.0, 40.0),
        Picture::new(&halves(4, 4), 0.0, 40.0),
    ] {
        assert_eq!(at(&drawn(&shown(picture), 1.0), 0, 20), 0);
    }
}

#[test]
fn another_image_is_drawn_and_the_same_one_not_again() {
    let now = Instant::now();
    let (one, two) = (halves(10, 10), halves(10, 10));
    let mut ui = shown(Picture::new(&one, 40.0, 40.0));
    drawn(&ui, 1.0);
    ui.show(Group::row().with(Picture::new(&one, 40.0, 40.0)), now);
    assert!(!ui.needs_frame());
    ui.show(Group::row().with(Picture::new(&two, 40.0, 40.0)), now);
    assert!(ui.needs_frame());
}

#[test]
fn it_does_not_get_smaller_next_to_a_long_text() {
    let now = Instant::now();
    let mut ui: Ui<u32> = Ui::new(Theme::dark());
    ui.set_size((SIDE as f32, SIDE as f32), now);
    let text = Label::new("Một dòng chữ rất dài mà cửa sổ này không đủ chỗ");
    let picture = Picture::new(&halves(40, 40), 40.0, 40.0);
    ui.show(Group::row().with(picture).with(text), now);
    let bitmap = drawn(&ui, 1.0);
    let row = (0..SIDE).find(|y| at(&bitmap, 0, *y) == RED).unwrap();
    assert_eq!(at(&bitmap, 39, row), BLUE);
    assert_eq!(at(&bitmap, 0, row + 39), RED);
}
