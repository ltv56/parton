//! Labels next to buttons: who gives way, and what it looks like.

use std::time::Instant;

use parton::{Frame, Surface};
use parton_ui::{Area, Button, Color, Group, Item, Label, Theme, Ui};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const LONG: &str =
    "Mở sổ từ mỗi khi máy khởi động, rồi nhắc ôn những từ sắp quên trong ngày hôm nay";
const BLACK: u32 = 0;

fn theme() -> Theme {
    Theme {
        window: Color::rgb(BLACK),
        ..Theme::dark()
    }
}

fn shown(content: impl Into<Item<u32>>, width: f32) -> Ui<u32> {
    let mut ui = Ui::new(theme());
    ui.set_size((width, 300.0), Instant::now());
    ui.show(content, Instant::now());
    ui
}

fn area(ui: &Ui<u32>, id: u32) -> Area {
    ui.area(&id).unwrap()
}

fn picture(ui: &Ui<u32>, width: u32) -> Bitmap {
    let bitmap = Bitmap::new(width, 300);
    let surface = Surface::new(96.0).unwrap();
    let draw = |frame: &Frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        let black = D2D1_COLOR_F {
            a: 1.0,
            ..Default::default()
        };
        unsafe { target.Clear(Some(&black)) };
        ui.draw(frame, Instant::now())
    };
    bitmap.draw(&surface, draw).unwrap();
    bitmap
}

/// The left, top, right and bottom edge of everything that is not black.
fn ink(bitmap: &Bitmap, columns: std::ops::Range<u32>, rows: std::ops::Range<u32>) -> [u32; 4] {
    let (pixels, width) = (bitmap.pixels(), bitmap.width());
    let mut ink = [u32::MAX, u32::MAX, 0, 0];
    for y in rows {
        for x in columns
            .clone()
            .filter(|x| pixels[(y * width + x) as usize] != BLACK)
        {
            ink = [
                ink[0].min(x),
                ink[1].min(y),
                ink[2].max(x + 1),
                ink[3].max(y + 1),
            ];
        }
    }
    ink
}

/// A setting with a button, and a button below it.
fn setting(label: Label) -> Group<u32> {
    let row = Group::row()
        .gap(20.0)
        .with(label.fill())
        .with(Button::new(1, "Đổi"));
    Group::column()
        .padding(10.0)
        .with(row)
        .with(Button::new(2, "Dưới"))
}

#[test]
fn a_button_stays_whole_at_the_right_edge() {
    let alone = area(&shown(Button::new(1, "Đổi"), 400.0), 1);
    let word = "x".repeat(300);
    for text in ["", "Ngắn", LONG, &word] {
        for label in [Label::new(text), Label::new(text).one_line()] {
            let button = area(&shown(setting(label), 400.0), 1);
            assert_eq!(button.right, 390.0, "{text}");
            assert_eq!(button.right - button.left, alone.right, "{text}");
        }
    }
}

#[test]
fn a_long_text_goes_on_below_or_ends_in_dots() {
    let top = |ui: &Ui<u32>| area(ui, 2).top;
    let short = shown(setting(Label::new("Ngắn")), 300.0);
    assert_eq!(top(&short), 54.0);

    let long = shown(setting(Label::new(LONG)), 300.0);
    assert!(top(&long) > 70.0, "{}", top(&long));
    let room = area(&long, 1).left as u32 - 20;
    let above = 0..top(&long) as u32;
    let [left, first, right, last] = ink(&picture(&long, 300), 0..room + 20, above);
    assert!(left >= 10 && right <= room, "{left} {right} {room}");
    // the middle of the button is in the middle of the text
    let button = area(&long, 1);
    let middle = (button.top + button.bottom) / 2.0;
    assert!((middle - (first + last) as f32 / 2.0).abs() < 4.0);

    let cut = shown(setting(Label::new(LONG).one_line()), 300.0);
    assert_eq!(top(&cut), 54.0);
    let bitmap = picture(&cut, 300);
    let [left, _, right, _] = ink(&bitmap, 0..room + 20, 0..50);
    assert!(
        left >= 10 && right <= room && right > room - 20,
        "{right} {room}"
    );
    // the dots: nothing in the upper half of the letters there
    let [_, first, _, last] = ink(&bitmap, right - 8..right, 0..50);
    assert!(last - first <= 3, "{first} {last}");
}

#[test]
fn it_looks_the_same_after_other_sizes() {
    // in a row a text is asked for its size in more ways than in a column
    let content = || {
        Group::column()
            .with(Label::new(LONG))
            .with(
                Group::row()
                    .with(Label::new(LONG))
                    .with(Label::new(LONG).quiet()),
            )
            .with(setting(Label::new(LONG)))
    };
    let mut ui = shown(content(), 700.0);
    for width in [250, 700, 300, 250, 300, 700, 250] {
        for height in [100.0, 500.0, 300.0] {
            ui.set_size((width as f32, height), Instant::now());
        }
        let fresh = shown(content(), width as f32);
        assert_eq!(area(&ui, 2), area(&fresh, 2), "{width}");
        let same = picture(&ui, width).pixels() == picture(&fresh, width).pixels();
        assert!(same, "{width}");
    }
}

#[test]
fn a_short_text_is_not_cut_for_a_long_one() {
    let row = |first| {
        let row = Group::row().with(Label::new(first));
        row.with(Button::new(1, "Đổi")).with(Label::new(LONG))
    };
    let alone = Group::row()
        .with(Label::new("Khởi động"))
        .with(Button::new(1, "Đổi"));
    // the longest word stays whole, and the text may go on below
    let left = area(&shown(row("Khởi"), 260.0), 1).left;
    let whole = Group::row()
        .with(Label::new("Khởi"))
        .with(Button::new(1, "Đổi"));
    assert_eq!(left, area(&shown(whole, 900.0), 1).left);
    assert!(area(&shown(row("Khởi động"), 260.0), 1).left <= area(&shown(alone, 900.0), 1).left);
}

#[test]
fn a_group_can_fill_a_row_too() {
    for text in ["Mỗi ngày", LONG] {
        let texts = Group::column()
            .gap(2.0)
            .fill()
            .with(Label::new("Nhắc ôn"))
            .with(Label::new(text).quiet());
        let row = Group::row()
            .padding(10.0)
            .with(texts)
            .with(Button::new(1, "Đổi"));
        assert_eq!(area(&shown(row, 300.0), 1).right, 290.0, "{text}");
    }
}

#[test]
fn a_title_is_larger_and_a_quiet_text_is_softer() {
    let look = |label: Label| {
        let bitmap = picture(&shown(label, 200.0), 200);
        let [_, top, _, bottom] = ink(&bitmap, 0..200, 0..300);
        let brightest = bitmap.pixels().into_iter().map(|pixel| pixel & 0xFF).max();
        (bottom - top, brightest.unwrap())
    };
    let (height, light) = look(Label::new("HIH"));
    assert_eq!(light, 0xF7);
    assert!(look(Label::new("HIH").title()).0 >= height + 3);
    let quiet = look(Label::new("HIH").quiet());
    assert_eq!(quiet, (height, 0xAC));
}

#[test]
fn a_label_does_nothing() {
    let now = Instant::now();
    let mut ui = shown(setting(Label::new("Ngắn")), 300.0);
    picture(&ui, 300);
    ui.mouse_moved(Some((15.0, 28.0)), now);
    assert!(!ui.mouse_down((15.0, 28.0), now));
    assert_eq!(ui.mouse_up((15.0, 28.0), now), None);
    assert!(!ui.needs_frame());
    ui.focus_next(false);
    assert_eq!(ui.press_focused(now), Some(1));
    ui.focus_next(false);
    ui.focus_next(false);
    assert_eq!(ui.press_focused(now), Some(1));
    ui.focus_next(true);
    assert_eq!(ui.press_focused(now), Some(2));
}

#[test]
fn a_small_text_is_smaller() {
    let now = Instant::now();
    let height = |label: Label| {
        let mut ui = Ui::new(Theme::light());
        ui.set_size((300.0, 300.0), now);
        let column = Group::column().gap(0.0).with(label);
        ui.show(column.with(Button::new(1, "Lưu")), now);
        ui.area(&1).unwrap().top
    };
    let [small, normal, title] = [
        Label::new("Mỗi ngày").small(),
        Label::new("Mỗi ngày"),
        Label::new("Mỗi ngày").title(),
    ]
    .map(height);
    assert!(small < normal && normal < title, "{small} {normal} {title}");
}

#[test]
fn the_lines_of_a_text_are_not_too_close() {
    let now = Instant::now();
    let height = |text: &str| {
        let mut ui = Ui::new(Theme::light());
        ui.set_size((300.0, 300.0), now);
        let column = Group::column().gap(0.0).with(Label::new(text));
        ui.show(column.with(Button::new(1, "Lưu")), now);
        ui.area(&1).unwrap().top
    };
    let line = height("Một\nHai\nBa") - height("Một\nHai");
    assert!(line >= 1.4 * Theme::light().font_size, "{line}");
}
