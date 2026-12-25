//! A picker: the pill under the chosen one, the mouse, and the keyboard.

use std::time::{Duration, Instant};

use parton::{Frame, Surface, animations_enabled};
use parton_ui::{Button, Color, Group, Key, Picker, Theme, Ui};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const TRACK: u32 = 0x202020;
const PILL: u32 = 0x0000FF;
const WIDTH: u32 = 320;

/// The choices 1, 2 and 3 between the buttons 10 and 20.
fn show(ui: &mut Ui<u32>, chosen: u32, now: Instant) {
    let picker = Picker::new("Cỡ chữ", chosen)
        .choice(1, "Nhỏ")
        .choice(2, "Bình thường")
        .choice(3, "Lớn");
    let column = Group::column()
        .padding(10.0)
        .with(Button::new(10, "Trên"))
        .with(picker)
        .with(Button::new(20, "Dưới"));
    ui.show(column, now);
}

fn shown(chosen: u32, now: Instant) -> Ui<u32> {
    let mut ui = Ui::new(Theme {
        fill: Color::rgb(TRACK),
        pill: Color::rgb(PILL),
        pill_shadows: Vec::new(),
        ..Theme::dark()
    });
    ui.set_size((WIDTH as f32, 160.0), now);
    show(&mut ui, chosen, now);
    ui
}

fn picture(ui: &Ui<u32>, now: Instant) -> Bitmap {
    let bitmap = Bitmap::new(WIDTH, 160);
    let surface = Surface::new(96.0).unwrap();
    let draw = |frame: &Frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        unsafe { target.Clear(Some(&Default::default())) };
        ui.draw(frame, now)
    };
    bitmap.draw(&surface, draw).unwrap();
    bitmap
}

/// How much of its round corners is missing in the row that [`pill`] looks at.
const CORNER: u32 = 4;

/// The left and the right edge of the pill, above the texts.
fn pill(ui: &Ui<u32>, now: Instant) -> Option<(u32, u32)> {
    let bitmap = picture(ui, now);
    let row = ui.area(&1).unwrap().top as u32 + 3;
    let mut pill = (0..WIDTH).filter(|x| bitmap.pixel(*x, row) == PILL);
    let first = pill.next()?;
    Some((first, pill.next_back().unwrap_or(first) + 1))
}

/// Where it should be for this choice.
fn under(ui: &Ui<u32>, choice: u32) -> Option<(u32, u32)> {
    let area = ui.area(&choice).unwrap();
    Some((area.left as u32 + CORNER, area.right as u32 - CORNER))
}

fn middle(ui: &Ui<u32>, id: u32) -> (f32, f32) {
    let area = ui.area(&id).unwrap();
    (
        (area.left + area.right) / 2.0,
        (area.top + area.bottom) / 2.0,
    )
}

#[test]
fn the_pill_is_under_the_chosen_one() {
    let now = Instant::now();
    for chosen in 1..=3 {
        let ui = shown(chosen, now);
        assert_eq!(pill(&ui, now), under(&ui, chosen));
    }
    assert_eq!(pill(&shown(99, now), now), None);
    // around them: the track, 3 wide, as high as a button
    let ui = shown(1, now);
    let (first, last) = (ui.area(&1).unwrap(), ui.area(&3).unwrap());
    assert_eq!((first.left, first.bottom - first.top), (13.0, 30.0));
    assert_eq!(ui.area(&20).unwrap().top, first.bottom + 3.0 + 8.0);
    let bitmap = picture(&ui, now);
    let row = first.top as u32 + 15;
    let right = last.right as u32;
    let edge = [9, 11, right + 1, right + 3].map(|x| bitmap.pixel(x, row));
    assert_eq!(edge, [0, TRACK, TRACK, 0]);
}

#[test]
fn a_click_only_tells_the_app() {
    let now = Instant::now();
    let mut ui = shown(1, now);
    let third = middle(&ui, 3);
    assert!(ui.mouse_down(third, now));
    assert_eq!(ui.mouse_up(third, now), Some(3));
    let later = now + Duration::from_secs(5);
    assert_eq!(pill(&ui, later), under(&ui, 1));
    show(&mut ui, 3, later);
    assert!(ui.needs_frame());
    let end = later + Duration::from_secs(5);
    assert_eq!(pill(&ui, end), under(&ui, 3));
    assert!(!ui.needs_frame());
}

#[test]
fn the_pill_moves_over_and_stays_inside() {
    if !animations_enabled() {
        return;
    }
    let now = Instant::now();
    let mut ui = shown(1, now);
    show(&mut ui, 3, now);
    let end = under(&ui, 3).unwrap();
    let edges: Vec<_> = (0..60)
        .map(|frame| pill(&ui, now + Duration::from_millis(frame * 8)).unwrap())
        .collect();
    assert_eq!(edges[0], under(&ui, 1).unwrap());
    assert!(
        edges.iter().any(|edge| edge.0 > 60 && edge.0 < end.0 - 20),
        "{edges:?}"
    );
    assert!(edges.iter().all(|edge| edge.1 <= end.1), "{edges:?}");
    // pressed against the end
    assert!(edges.iter().any(|edge| edge.0 > end.0), "{edges:?}");

    // A new size of the window or the same choice again is no reason to move.
    let later = now + Duration::from_secs(5);
    picture(&ui, later);
    ui.set_size((WIDTH as f32, 170.0), later);
    show(&mut ui, 3, later);
    assert_eq!(pill(&ui, later), Some(end));
    assert!(!ui.needs_frame());
}

#[test]
fn tab_stops_once_and_the_arrows_choose() {
    let now = Instant::now();
    let mut ui = shown(2, now);
    assert_eq!(ui.key(Key::Right), None);
    let tab = |ui: &mut Ui<u32>, back| {
        ui.focus_next(back);
        ui.press_focused(now)
    };
    assert_eq!(tab(&mut ui, false), Some(10));
    assert_eq!(ui.key(Key::Right), None);
    assert_eq!(tab(&mut ui, false), Some(2));
    assert_eq!(tab(&mut ui, false), Some(20));
    assert_eq!(tab(&mut ui, true), Some(2));

    assert_eq!(ui.key(Key::Right), Some(3));
    assert!(ui.needs_frame());
    show(&mut ui, 3, now);
    assert_eq!(ui.key(Key::Right), None);
    assert_eq!(ui.key(Key::Down), None);
    assert_eq!(ui.key(Key::Left), Some(2));
    assert_eq!(ui.key(Key::Up), Some(1));
    assert_eq!(ui.key(Key::Down), Some(2));
    // The app did not want that. Tab goes on from there anyway.
    assert_eq!(tab(&mut ui, false), Some(20));
    assert_eq!(tab(&mut ui, true), Some(3));

    // nothing is chosen: the first one
    show(&mut ui, 99, now);
    ui.focus_next(true);
    assert_eq!(tab(&mut ui, false), Some(1));
}

#[test]
fn the_line_of_the_keyboard_is_around_all_of_it() {
    let now = Instant::now();
    let mut ui = shown(2, now);
    ui.focus_next(false);
    ui.focus_next(false);
    let bitmap = picture(&ui, now);
    let (row, right) = (middle(&ui, 1).1 as u32, ui.area(&3).unwrap().right as u32);
    let line = [6, 7, right + 5, right + 6].map(|x| bitmap.pixel(x, row));
    assert_eq!(line, [0xF4F3F7; 4]);
}

#[test]
fn one_or_no_choice_is_fine_too() {
    let now = Instant::now();
    let mut ui = shown(1, now);
    ui.show(Picker::new("Trống", 1), now);
    picture(&ui, now);
    ui.focus_next(false);
    assert_eq!(ui.press_focused(now), None);
    ui.show(Picker::new("Một", 1).choice(1, "Chỉ một"), now);
    ui.focus_next(false);
    assert_eq!(ui.key(Key::Right), None);
    assert_eq!(pill(&ui, now), under(&ui, 1));
}

#[test]
fn the_line_is_only_there_in_the_window_the_user_types_in() {
    let now = Instant::now();
    let mut ui = shown(2, now);
    ui.focus_next(false);
    ui.focus_next(false);
    let ring = |ui: &Ui<u32>| picture(ui, now).pixel(6, middle(ui, 1).1 as u32) == 0xF4F3F7;
    assert!(ring(&ui));
    ui.set_active(false);
    assert!(ui.needs_frame());
    assert!(!ring(&ui));
    ui.set_active(false);
    assert!(!ui.needs_frame());
    ui.set_active(true);
    assert!(ui.needs_frame());
    assert!(ring(&ui));
}
