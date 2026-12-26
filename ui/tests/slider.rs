//! A slider: where the knob is, the mouse, and the keyboard.

use std::time::{Duration, Instant};

use parton::{Frame, Surface, animations_enabled};
use parton_ui::{Button, Color, Group, Key, Label, Slider, Theme, Ui};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const KNOB: u32 = 0x0000FF;
const FILLED: u32 = 0x00FF00;
const EMPTY: u32 = 0x202020;
const Y: f32 = 26.0;

fn slider(value: f64) -> Slider<u32> {
    Slider::new(1, "Cỡ chữ", value).range(0.0, 100.0).step(1.0)
}

/// It goes from 10 to 234, so the middle of the knob is at 22 + 2 * the value.
fn shown(slider: Slider<u32>, now: Instant) -> Ui<u32> {
    let mut ui = Ui::new(Theme {
        accent: Color::rgb(FILLED),
        track: Color::rgb(EMPTY),
        handle: Color::rgb(KNOB),
        knob_shadows: Vec::new(),
        ..Theme::dark()
    });
    ui.set_size((244.0, 100.0), now);
    show(&mut ui, slider, now);
    ui
}

fn show(ui: &mut Ui<u32>, slider: Slider<u32>, now: Instant) {
    let column = Group::column().padding(10.0).with(slider);
    ui.show(column.with(Button::new(2, "Lưu")), now);
}

fn picture(ui: &Ui<u32>, now: Instant) -> Bitmap {
    let bitmap = Bitmap::new(244, 100);
    let surface = Surface::new(96.0).unwrap();
    let draw = |frame: &Frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        unsafe { target.Clear(Some(&Default::default())) };
        ui.draw(frame, now)
    };
    bitmap.draw(&surface, draw).unwrap();
    bitmap
}

/// The first and the last whole pixel of the knob, in its middle.
fn knob(ui: &Ui<u32>, now: Instant) -> (u32, u32) {
    let bitmap = picture(ui, now);
    let mut knob = (0..244).filter(|x| bitmap.pixel(*x, Y as u32) == KNOB);
    (knob.next().unwrap(), knob.next_back().unwrap())
}

/// Of the knob, also while it is held and larger.
fn middle(ui: &Ui<u32>, now: Instant) -> f32 {
    let (first, last) = knob(ui, now);
    (first + last) as f32 / 2.0
}

fn around(value: u32) -> (u32, u32) {
    (11 + 2 * value, 32 + 2 * value)
}

#[test]
fn the_knob_is_where_the_value_is() {
    let now = Instant::now();
    for value in [0, 30, 100] {
        let ui = shown(slider(value.into()), now);
        assert_eq!(knob(&ui, now), around(value));
    }
    let bitmap = picture(&shown(slider(30.0), now), now);
    let line = [9, 12, 60, 100, 231, 234].map(|x| bitmap.pixel(x, Y as u32));
    assert_eq!(line, [0, FILLED, FILLED, EMPTY, EMPTY, 0]);
    // 6 high
    let line = [22, 23, 28, 29].map(|y| bitmap.pixel(50, y));
    assert_eq!(line, [0, FILLED, FILLED, 0]);
}

#[test]
fn it_takes_the_room_there_is() {
    let now = Instant::now();
    let mut ui = Ui::new(Theme::dark());
    ui.set_size((300.0, 200.0), now);
    let row = Group::row()
        .gap(10.0)
        .with(Label::new("Cỡ"))
        .with(slider(1.0))
        .with(Button::new(2, "Lưu"));
    ui.show(row, now);
    let (slider, button) = (ui.area(&1).unwrap(), ui.area(&2).unwrap());
    assert_eq!((button.right, slider.right), (300.0, button.left - 10.0));
    assert_eq!(slider.bottom - slider.top, 32.0);
    assert!(slider.right - slider.left > 150.0);
    ui.set_size((60.0, 200.0), now);
    let slider = ui.area(&1).unwrap();
    assert_eq!(slider.right - slider.left, 120.0);
}

#[test]
fn a_click_on_the_line_takes_the_knob_there() {
    let now = Instant::now();
    let mut ui = shown(slider(10.0), now);
    assert_eq!(ui.new_value(), None);
    assert!(ui.mouse_down((22.0 + 2.0 * 70.3, Y), now));
    assert_eq!(ui.new_value(), Some((1, 70.0)));
    // Only the app moves it.
    assert_eq!(middle(&ui, now), 41.5);
    assert_eq!(ui.new_value(), None);
    show(&mut ui, slider(70.0), now);
    let later = now + Duration::from_secs(5);
    let (first, last) = knob(&ui, later);
    // a bit larger while it is held
    assert_eq!((first, last), (around(70).0 - 3, around(70).1 + 3));
    assert_eq!(ui.mouse_up((162.0, Y), later), Some(1));
    assert_eq!(ui.new_value(), None);
    assert_eq!(knob(&ui, later + Duration::from_secs(5)), around(70));
}

#[test]
fn the_knob_stays_under_the_mouse() {
    let now = Instant::now();
    let mut ui = shown(slider(50.0), now);
    // 6 to the right of its middle: taking it is not moving it
    assert!(ui.mouse_down((128.0, Y), now));
    assert_eq!(ui.new_value(), None);
    ui.mouse_moved(Some((138.0, Y)), now);
    assert_eq!(ui.new_value(), Some((1, 55.0)));
    show(&mut ui, slider(55.0), now);
    let (first, last) = knob(&ui, now);
    assert_eq!((first + last) / 2, 131);

    // up and down does not matter, and only the last place counts
    ui.mouse_moved(Some((200.0, -300.0)), now);
    ui.mouse_moved(Some((168.0, 900.0)), now);
    assert_eq!(ui.new_value(), Some((1, 70.0)));
    ui.mouse_moved(Some((2000.0, Y)), now);
    assert_eq!(ui.new_value(), Some((1, 100.0)));
    // back to where the app has it
    ui.mouse_moved(Some((150.0, Y)), now);
    ui.mouse_moved(Some((138.0, Y)), now);
    assert_eq!(ui.new_value(), None);

    assert_eq!(ui.mouse_up((-40.0, 500.0), now), Some(1));
    assert_eq!(ui.new_value(), Some((1, 0.0)));
    ui.mouse_moved(Some((200.0, Y)), now);
    assert_eq!(ui.new_value(), None);
}

#[test]
fn it_ends_when_the_mouse_is_taken_away() {
    let now = Instant::now();
    let mut ui = shown(slider(50.0), now);
    ui.mouse_down((122.0, Y), now);
    ui.mouse_lost(now);
    ui.mouse_moved(Some((200.0, Y)), now);
    assert_eq!(ui.new_value(), None);
    assert_eq!(ui.mouse_up((200.0, Y), now), None);

    // A slider that is gone has no new value.
    ui.mouse_down((200.0, Y), now);
    ui.show(Button::new(2, "Lưu"), now);
    assert_eq!(ui.new_value(), None);
}

#[test]
fn keys_move_it() {
    let now = Instant::now();
    let mut ui = shown(slider(50.0), now);
    assert_eq!(ui.key(Key::Right), None);
    assert_eq!(ui.new_value(), None);
    ui.focus_next(false);
    assert_eq!(ui.key(Key::Right), None);
    assert_eq!(ui.new_value(), Some((1, 51.0)));
    // faster than the app
    ui.key(Key::Up);
    ui.key(Key::Up);
    ui.key(Key::PageUp);
    assert_eq!(ui.new_value(), Some((1, 62.0)));
    ui.key(Key::End);
    ui.key(Key::Left);
    assert_eq!(ui.new_value(), Some((1, 99.0)));
    // Enter and Space have nothing to do here.
    assert_eq!(ui.press_focused(now), None);

    show(&mut ui, slider(50.0).enabled(false), now);
    ui.key(Key::Right);
    assert_eq!(ui.new_value(), None);
    assert!(!ui.mouse_down((122.0, Y), now));
}

#[test]
fn it_glides_unless_the_mouse_has_it() {
    let now = Instant::now();
    let mut ui = shown(slider(20.0), now);
    show(&mut ui, slider(80.0), now);
    if animations_enabled() {
        assert_eq!(knob(&ui, now), around(20));
        assert!(ui.needs_frame());
    }
    assert_eq!(knob(&ui, now + Duration::from_secs(5)), around(80));
    ui.mouse_down((22.0, Y), now);
    show(&mut ui, slider(0.0), now);
    assert_eq!(middle(&ui, now), 21.5);
}

#[test]
fn no_line_is_seen_through_a_pale_knob() {
    let now = Instant::now();
    let bitmap = picture(&shown(slider(50.0).enabled(false), now), now);
    let row = |y: u32| [115, 122, 129].map(|x| bitmap.pixel(x, y));
    assert_eq!(row(Y as u32), row(Y as u32 - 6));
}

#[test]
fn its_text_is_there_while_it_is_held() {
    let now = Instant::now();
    let later = now + Duration::from_secs(5);
    let theme = Theme {
        tip: Color::rgb(0xFF0000),
        ..Theme::dark()
    };
    let mut ui = Ui::new(theme);
    ui.set_size((244.0, 100.0), now);
    let show = |ui: &mut Ui<u32>, text: &str| {
        let slider = slider(50.0).text(text);
        ui.show(Group::column().padding(50.0).with(slider), now);
    };
    show(&mut ui, "50%");
    // the knob is at 110 to 134 and 54 to 78, the text ends 8 above it
    let red = |ui: &Ui<u32>, now: Instant| {
        let bitmap = picture(ui, now);
        let column: Vec<_> = (0..100).map(|y| bitmap.pixel(122, y) == 0xFF0000).collect();
        column.iter().rposition(|red| *red)
    };
    assert_eq!(red(&ui, later), None);
    ui.mouse_down((122.0, 66.0), now);
    assert_eq!(red(&ui, later), Some(45));
    show(&mut ui, "");
    assert_eq!(red(&ui, later), None);
    show(&mut ui, "50%");
    ui.mouse_up((122.0, 66.0), later);
    assert_eq!(red(&ui, later + Duration::from_secs(5)), None);
}
