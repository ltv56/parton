//! A switch: what the app hears of it, and how it moves.

use std::time::{Duration, Instant};

use parton::{Frame, Surface, animations_enabled};
use parton_ui::{Color, Group, Label, Switch, Theme, Ui};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const TRACK: u32 = 0x404040;
const KNOB: u32 = 0x00FF00;
const ACCENT: u32 = 0x0000FF;
const ON_ACCENT: u32 = 0xFF0000;
/// On the switch.
const ON_IT: (f32, f32) = (44.0, 34.0);

fn show(ui: &mut Ui<u32>, on: bool, now: Instant) {
    let row = Group::row().padding(20.0);
    ui.show(row.with(Switch::new(1, "Khởi động cùng Windows", on)), now);
}

/// A switch from 20, 20 to 68, 48.
fn shown(on: bool, now: Instant) -> Ui<u32> {
    let mut ui = Ui::new(Theme {
        track: Color::rgb(TRACK),
        knob: Color::rgb(KNOB),
        knob_shadows: Vec::new(),
        accent: Color::rgb(ACCENT),
        on_accent: Color::rgb(ON_ACCENT),
        ..Theme::dark()
    });
    ui.set_size((90.0, 68.0), now);
    show(&mut ui, on, now);
    ui
}

/// The colours from left to right through the middle.
fn row(ui: &Ui<u32>, now: Instant) -> Vec<u32> {
    let bitmap = Bitmap::new(90, 68);
    let surface = Surface::new(96.0).unwrap();
    let draw = |frame: &Frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        unsafe { target.Clear(Some(&Default::default())) };
        ui.draw(frame, now)
    };
    bitmap.draw(&surface, draw).unwrap();
    (0..90).map(|x| bitmap.pixel(x, 34)).collect()
}

/// Where the knob starts, and how wide it is. Without the pixels at its edge, they are mixed.
fn knob(row: &[u32], color: u32) -> (usize, usize) {
    let start = row.iter().position(|pixel| *pixel == color).unwrap();
    (start, row.iter().filter(|pixel| **pixel == color).count())
}

#[test]
fn it_shows_whether_it_is_on() {
    let now = Instant::now();
    let off = row(&shown(false, now), now);
    assert_eq!((off[19], off[21], off[66], off[68]), (0, TRACK, TRACK, 0));
    assert_eq!(knob(&off, KNOB), (24, 20));
    let on = row(&shown(true, now), now);
    assert_eq!((on[19], on[21], on[66], on[68]), (0, ACCENT, ACCENT, 0));
    assert_eq!(knob(&on, ON_ACCENT), (44, 20));
}

#[test]
fn only_the_app_turns_it_on() {
    let now = Instant::now();
    let mut ui = shown(false, now);
    assert!(ui.mouse_down(ON_IT, now));
    assert_eq!(ui.mouse_up(ON_IT, now), Some(1));
    let later = now + Duration::from_secs(5);
    assert_eq!(knob(&row(&ui, later), KNOB), (24, 20));
    ui.focus_next(false);
    assert_eq!(ui.press_focused(later), Some(1));

    show(&mut ui, true, later);
    assert!(ui.needs_frame());
    let end = later + Duration::from_secs(5);
    assert_eq!(knob(&row(&ui, end), ON_ACCENT), (44, 20));
    assert!(!ui.needs_frame());
}

#[test]
fn the_knob_moves_over_and_gets_wider_when_held() {
    if !animations_enabled() {
        return;
    }
    let now = Instant::now();
    let after = |ms| now + Duration::from_millis(ms);
    let mut ui = shown(false, now);
    row(&ui, now);
    show(&mut ui, true, now);
    let places: Vec<_> = (0..12)
        .map(|frame| {
            let row = row(&ui, after(frame * 10));
            // red and green: a lot in both colours of the knob, little in those of the track
            let knob = |pixel: &u32| (pixel >> 16 & 0xFF) + (pixel >> 8 & 0xFF) > 0xC0;
            row.iter().position(knob).unwrap()
        })
        .collect();
    assert!(
        places.is_sorted() && places[0] < 25 && places[11] > 40,
        "{places:?}"
    );
    assert!(
        places.windows(2).all(|two| two[1] - two[0] < 10),
        "{places:?}"
    );

    assert!(ui.needs_frame());

    // Showing the same again does not start over.
    show(&mut ui, true, after(5000));
    row(&ui, after(5000));
    assert!(!ui.needs_frame());

    ui.mouse_down(ON_IT, after(5000));
    assert_eq!(knob(&row(&ui, after(9000)), ON_ACCENT), (38, 26));
}

#[test]
fn it_sits_at_the_end_of_a_row() {
    let now = Instant::now();
    let mut ui = shown(false, now);
    let label = Label::new("Mở sổ từ mỗi khi máy khởi động").fill();
    let row = Group::row().padding(10.0).with(label);
    ui.set_size((200.0, 100.0), now);
    ui.show(row.with(Switch::new(1, "Khởi động", false)), now);
    let area = ui.area(&1).unwrap();
    assert_eq!((area.left, area.right), (142.0, 190.0));
    assert_eq!(area.bottom - area.top, 28.0);
}
