//! Files become images.

use std::time::Instant;

use parton::{Frame, Surface};
use parton_ui::{Group, Image, Picture, Theme, Ui};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

/// A TIFF file is simple to write, can be see-through, and has the same note as a photo on how to hold it. `turn` is
/// that note.
fn tiff(width: u32, height: u32, turn: u32, rgba: &[u8]) -> Vec<u8> {
    let bits_at = 8 + rgba.len() as u32;
    let list_at = bits_at + 8;
    let mut file = b"II*\0".to_vec();
    file.extend(list_at.to_le_bytes());
    file.extend(rgba);
    file.extend([8u16; 4].map(u16::to_le_bytes).as_flattened());
    // tag, kind (3 is u16, 4 is u32), count, value
    let notes: [(u32, u32, u32, u32); 11] = [
        (256, 4, 1, width),
        (257, 4, 1, height),
        (258, 3, 4, bits_at),
        (259, 3, 1, 1),
        (262, 3, 1, 2),
        (273, 4, 1, 8),
        (274, 3, 1, turn),
        (277, 3, 1, 4),
        (278, 4, 1, height),
        (279, 4, 1, rgba.len() as u32),
        (338, 3, 1, 2),
    ];
    file.extend((notes.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in notes {
        file.extend((tag as u16).to_le_bytes());
        file.extend((kind as u16).to_le_bytes());
        file.extend(count.to_le_bytes());
        file.extend(value.to_le_bytes());
    }
    file.extend([0; 4]);
    file
}

/// Each pixel as large as one of the screen, on black.
fn pixels(image: &Image) -> Vec<Vec<u32>> {
    let now = Instant::now();
    let (width, height) = image.size();
    let mut ui: Ui<u32> = Ui::new(Theme::dark());
    ui.set_size((width as f32, height as f32), now);
    let picture = Picture::new(image, width as f32, height as f32);
    ui.show(Group::row().with(picture), now);
    let bitmap = Bitmap::new(width, height);
    let draw = |frame: &Frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        unsafe { target.Clear(Some(&Default::default())) };
        ui.draw(frame, now)
    };
    bitmap.draw(&Surface::new(96.0).unwrap(), draw).unwrap();
    let row = |y| (0..width).map(|x| bitmap.pixel(x, y) & 0xFFFFFF).collect();
    (0..height).map(row).collect()
}

/// Red, green and blue above white, black and yellow.
const SIX: [[u8; 4]; 6] = [
    [255, 0, 0, 255],
    [0, 255, 0, 255],
    [0, 0, 255, 255],
    [255, 255, 255, 255],
    [0, 0, 0, 255],
    [255, 255, 0, 255],
];

#[test]
fn a_photo_is_turned_as_it_was_taken() {
    let (r, g, b, w, k, y) = (0xFF0000, 0x00FF00, 0x0000FF, 0xFFFFFF, 0, 0xFFFF00);
    let right = [
        vec![vec![r, g, b], vec![w, k, y]],
        vec![vec![b, g, r], vec![y, k, w]],
        vec![vec![y, k, w], vec![b, g, r]],
        vec![vec![w, k, y], vec![r, g, b]],
        vec![vec![r, w], vec![g, k], vec![b, y]],
        vec![vec![w, r], vec![k, g], vec![y, b]],
        vec![vec![y, b], vec![k, g], vec![w, r]],
        vec![vec![b, y], vec![g, k], vec![r, w]],
    ];
    for (turn, right) in (1..).zip(right) {
        let file = tiff(3, 2, turn, SIX.as_flattened());
        assert_eq!(pixels(&Image::read(&file, 100).unwrap()), right, "{turn}");
    }
}

#[test]
fn a_large_one_gets_as_small_as_asked() {
    let grey = |width: u32, height: u32| {
        let all = [120, 120, 120, 255].repeat((width * height) as usize);
        tiff(width, height, 1, &all)
    };
    for ((width, height), largest, right) in [
        ((400, 100), 40, (40, 10)),
        ((100, 400), 40, (10, 40)),
        ((400, 1), 40, (40, 1)),
        ((400, 225), 100, (100, 56)),
        ((40, 30), 40, (40, 30)),
        ((40, 30), 0, (1, 1)),
        ((40, 30), u32::MAX, (40, 30)),
    ] {
        let image = Image::read(&grey(width, height), largest).unwrap();
        assert_eq!(image.size(), right);
        let same = |pixel: &u32| *pixel == 0x787878;
        assert!(pixels(&image).iter().flatten().all(same));
    }
}

#[test]
fn what_cannot_be_seen_does_not_colour_the_edge() {
    // every other column is red, and the others would be green if one could see them
    let row = [[255, 0, 0, 255], [0, 255, 0, 0]].as_flattened().repeat(40);
    let image = Image::read(&tiff(80, 8, 1, &row.repeat(8)), 20).unwrap();
    for pixel in pixels(&image).iter().flatten() {
        assert_eq!(pixel & 0x00FFFF, 0, "{pixel:06X}");
        assert!((0x70..0x90).contains(&(pixel >> 16)), "{pixel:06X}");
    }
}

#[test]
fn a_broken_file_is_an_error() {
    let whole = tiff(3, 2, 1, SIX.as_flattened());
    assert!(Image::read(&[], 100).is_err());
    assert!(Image::read(b"not a picture at all", 100).is_err());
    assert!(Image::read(&whole[..whole.len() - 60], 100).is_err());
}

#[test]
fn another_thread_can_read_it() {
    let read = || Image::read(&tiff(3, 2, 1, SIX.as_flattened()), 100);
    let image = std::thread::spawn(read).join().unwrap().unwrap();
    assert_eq!(image.size(), (3, 2));
}
