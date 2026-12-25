//! A checkbox: the box, the tick, and the text next to it.

use std::time::{Duration, Instant};

use parton::{Frame, Surface, animations_enabled};
use parton_ui::{Button, Checkbox, Color, Group, Theme, Ui};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const FIELD: u32 = 0x202020;
const EDGE: u32 = 0x00FFFF;
const ACCENT: u32 = 0x0000FF;
const TICK: u32 = 0xFF0000;
const LONG: &str = "Nhắc ôn những từ sắp quên trong ngày, kể cả khi đang mở cửa sổ khác";

fn show(ui: &mut Ui<u32>, text: &str, ticked: bool, now: Instant) {
    let column = Group::column()
        .padding(20.0)
        .with(Checkbox::new(1, text, ticked))
        .with(Button::new(2, "Lưu"));
    ui.show(column, now);
}

fn shown(text: &str, ticked: bool, now: Instant) -> Ui<u32> {
    let mut ui = Ui::new(Theme {
        field: Color::rgb(FIELD),
        quiet: Color::rgb(EDGE),
        accent: Color::rgb(ACCENT),
        on_accent: Color::rgb(TICK),
        ..Theme::dark()
    });
    ui.set_size((220.0, 200.0), now);
    show(&mut ui, text, ticked, now);
    ui
}

fn picture(ui: &Ui<u32>, now: Instant) -> Bitmap {
    let bitmap = Bitmap::new(220, 200);
    let surface = Surface::new(96.0).unwrap();
    let draw = |frame: &Frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        unsafe { target.Clear(Some(&Default::default())) };
        ui.draw(frame, now)
    };
    bitmap.draw(&surface, draw).unwrap();
    bitmap
}

/// How many pixels of the box have the colour of the tick.
fn ticked(bitmap: &Bitmap) -> usize {
    let inside = (20..42).flat_map(|x| (20..46).map(move |y| (x, y)));
    inside.filter(|(x, y)| bitmap.pixel(*x, *y) == TICK).count()
}

#[test]
fn it_shows_whether_it_is_ticked() {
    let now = Instant::now();
    let empty = picture(&shown("Âm thanh", false, now), now);
    // the box is from 20, 21 to 42, 43
    let row = [19, 20, 25, 41, 42].map(|x| empty.pixel(x, 32));
    assert_eq!(row, [0, EDGE, FIELD, EDGE, 0]);
    assert_eq!(ticked(&empty), 0);
    let full = picture(&shown("Âm thanh", true, now), now);
    let row = [19, 20, 22, 41, 42].map(|x| full.pixel(x, 32));
    assert_eq!(row, [0, ACCENT, ACCENT, ACCENT, 0]);
    assert!(ticked(&full) > 15, "{}", ticked(&full));
}

#[test]
fn a_click_on_the_text_counts_and_only_the_app_ticks_it() {
    let now = Instant::now();
    let mut ui = shown("Âm thanh", false, now);
    let area = ui.area(&1).unwrap();
    let on_text = (area.right - 3.0, area.bottom - 3.0);
    assert!(area.right > 80.0);
    assert!(ui.mouse_down(on_text, now));
    assert_eq!(ui.mouse_up(on_text, now), Some(1));
    let later = now + Duration::from_secs(5);
    assert_eq!(ticked(&picture(&ui, later)), 0);
    show(&mut ui, "Âm thanh", true, later);
    assert!(ticked(&picture(&ui, later + Duration::from_secs(5))) > 15);
    // and not beside it
    assert!(!ui.mouse_down((area.right + 3.0, 32.0), later));
}

#[test]
fn the_tick_is_drawn_bit_by_bit_and_the_box_gives_way() {
    if !animations_enabled() {
        return;
    }
    let now = Instant::now();
    let after = |ms| now + Duration::from_millis(ms);
    let mut ui = shown("Âm thanh", false, now);
    show(&mut ui, "Âm thanh", true, now);
    let sizes: Vec<_> = (0..10)
        .map(|frame| ticked(&picture(&ui, after(frame * 12))))
        .collect();
    let full = sizes[9];
    let between = sizes.iter().filter(|size| (1..full - 5).contains(*size));
    assert!(sizes.is_sorted() && between.count() >= 3, "{sizes:?}");

    ui.mouse_down((30.0, 32.0), after(5000));
    let held = picture(&ui, after(9000));
    assert_eq!((held.pixel(20, 32), held.pixel(23, 32)), (0, ACCENT));
}

#[test]
fn a_long_text_goes_on_below_and_the_box_stays_at_the_top() {
    let now = Instant::now();
    let (short, long) = (shown("Âm thanh", false, now), shown(LONG, false, now));
    let height = |ui: &Ui<u32>| ui.area(&1).map(|area| area.bottom - area.top).unwrap();
    assert_eq!(height(&short), 24.0);
    assert!(height(&long) > 50.0);
    assert_eq!(long.area(&2).unwrap().top, 28.0 + height(&long));
    let bitmap = picture(&long, now);
    assert_eq!(bitmap.pixel(20, 32), EDGE);
    // nothing under the box, and nothing past the padding
    let bottom = long.area(&1).unwrap().bottom as u32;
    assert!((46..bottom).all(|y| (20..50).all(|x| bitmap.pixel(x, y) == 0)));
    assert!((20..bottom).all(|y| (201..220).all(|x| bitmap.pixel(x, y) == 0)));
}

#[test]
fn the_line_of_the_keyboard_is_around_the_box() {
    let now = Instant::now();
    let mut ui = shown("Âm thanh", false, now);
    ui.focus_next(false);
    let bitmap = picture(&ui, now);
    assert_eq!(bitmap.pixel(17, 32), 0xF4F3F7);
    assert_eq!(bitmap.pixel(44, 32), 0xF4F3F7);
}
