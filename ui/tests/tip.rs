//! A tip for a button: when it is there.

use std::time::{Duration, Instant};

use parton::{Frame, Surface, animations_enabled};
use parton_ui::{Button, Color, Group, Key, Theme, Ui};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const TIP: u32 = 0x00FF00;
const HALF: Duration = Duration::from_millis(500);
const MS: Duration = Duration::from_millis(1);

/// The buttons 1 and 2 have a tip, 2 is off, and 3 has none. Each one is 36 high, with 60 between them.
fn show(ui: &mut Ui<u32>, tip: &str, now: Instant) {
    let column = Group::column()
        .gap(60.0)
        .with(Button::new(1, "Lưu").tip(tip))
        .with(Button::new(2, "Gửi").tip("Chưa có mạng").enabled(false))
        .with(Button::new(3, "Đóng"));
    ui.show(column, now);
}

fn shown(now: Instant) -> Ui<u32> {
    let mut ui = Ui::new(Theme {
        tip: Color::rgb(TIP),
        ..Theme::dark()
    });
    ui.set_size((300.0, 300.0), now);
    show(&mut ui, "Ctrl+S", now);
    ui
}

/// The rows where a tip is.
fn rows(ui: &Ui<u32>, now: Instant) -> Vec<u32> {
    let bitmap = Bitmap::new(300, 300);
    let surface = Surface::new(96.0).unwrap();
    let draw = |frame: &Frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        unsafe { target.Clear(Some(&Default::default())) };
        ui.draw(frame, now)
    };
    bitmap.draw(&surface, draw).unwrap();
    (0..300).filter(|y| bitmap.pixel(9, *y) == TIP).collect()
}

fn on(button: u32) -> Option<(f32, f32)> {
    Some((10.0, 18.0 + 96.0 * (button - 1) as f32))
}

#[test]
fn it_comes_when_the_mouse_rests() {
    let now = Instant::now();
    let mut ui = shown(now);
    assert_eq!(ui.tick(now), None);
    ui.mouse_moved(on(1), now);
    assert_eq!(ui.tick(now), Some(HALF));
    ui.mouse_moved(Some((12.0, 20.0)), now + 100 * MS);
    assert_eq!(ui.tick(now + 100 * MS), Some(400 * MS));
    let done = now + Duration::from_secs(1);
    assert_eq!(rows(&ui, done), []);
    assert!(!ui.needs_frame());

    assert_eq!(ui.tick(now + HALF), None);
    assert!(ui.needs_frame());
    if animations_enabled() {
        assert_eq!(rows(&ui, now + HALF), []);
        assert!(ui.needs_frame());
    }
    let there = rows(&ui, done);
    assert_eq!(there[0], 45);
    assert!((25..32).contains(&there.len()), "{there:?}");
    assert!(!ui.needs_frame());
    // It is there already.
    assert_eq!(ui.tick(done), None);
    assert!(!ui.needs_frame());

    ui.mouse_moved(None, done);
    assert_eq!(ui.tick(done), None);
    assert!(ui.needs_frame());
    assert_eq!(rows(&ui, done), []);
}

#[test]
fn the_next_one_comes_at_once() {
    let now = Instant::now();
    let mut ui = shown(now);
    ui.mouse_moved(on(1), now);
    ui.tick(now);
    ui.tick(now + HALF);
    ui.mouse_moved(on(2), now + HALF);
    assert_eq!(ui.tick(now + HALF), None);
    assert_eq!(rows(&ui, now + 2 * HALF)[0], 96 + 45);
    ui.mouse_moved(on(3), now + 2 * HALF);
    assert_eq!(ui.tick(now + 2 * HALF), None);
    assert_eq!(rows(&ui, now + 3 * HALF), []);
}

#[test]
fn a_click_or_a_key_sends_it_away() {
    let now = Instant::now();
    let later = now + 4 * HALF;
    let uses: [fn(&mut Ui<u32>, Instant); 3] = [
        |ui, now| {
            ui.mouse_down((10.0, 18.0), now);
            assert_eq!(ui.tick(now), None);
            ui.mouse_up((10.0, 18.0), now);
        },
        |ui, now| {
            ui.press_focused(now);
        },
        |ui, _| {
            ui.key(Key::Down);
        },
    ];
    for used in uses {
        for wait in [Duration::ZERO, HALF] {
            let mut ui = shown(now);
            ui.mouse_moved(on(1), now);
            ui.tick(now);
            ui.tick(now + wait);
            used(&mut ui, now + wait);
            assert_eq!(ui.tick(later), None);
            assert_eq!(rows(&ui, later), []);
            // Somewhere else and back.
            ui.mouse_moved(on(3), later);
            ui.tick(later);
            ui.mouse_moved(on(1), later);
            assert_eq!(ui.tick(later), Some(HALF));
        }
    }
}

#[test]
fn the_keyboard_brings_it_too() {
    let now = Instant::now();
    let mut ui = shown(now);
    ui.focus_next(false);
    assert_eq!(ui.tick(now), Some(HALF));
    ui.set_active(false);
    assert_eq!(ui.tick(now), None);
    ui.set_active(true);
    ui.tick(now);
    ui.tick(now + HALF);
    assert_eq!(rows(&ui, now + 2 * HALF)[0], 45);
    ui.focus_next(false);
    ui.tick(now + HALF);
    assert_eq!(rows(&ui, now + 2 * HALF), []);
}

#[test]
fn it_goes_with_its_text_and_its_button() {
    let now = Instant::now();
    let there = || {
        let mut ui = shown(now);
        ui.mouse_moved(on(1), now);
        ui.tick(now);
        ui.tick(now + HALF);
        ui
    };
    let later = now + 2 * HALF;
    let mut ui = there();
    show(&mut ui, "Ctrl+S\nhoặc Ctrl+Enter", now);
    ui.tick(now + HALF);
    assert!(rows(&ui, later).len() > 40);
    let mut ui = there();
    show(&mut ui, "", now);
    ui.tick(now + HALF);
    assert_eq!(rows(&ui, later), []);
    let mut ui = there();
    let font_size = 40.0;
    ui.set_theme(
        Theme {
            tip: Color::rgb(TIP),
            font_size,
            ..Theme::dark()
        },
        now,
    );
    ui.tick(now + HALF);
    ui.tick(later);
    assert!(rows(&ui, later + HALF).len() > 40);
    let mut ui = there();
    ui.show(Button::new(3, "Đóng"), now);
    assert_eq!(rows(&ui, later), []);
}

#[test]
fn the_mouse_or_the_keyboard_whichever_was_used_last() {
    let now = Instant::now();
    let mut ui = shown(now);
    // a click, and the mouse stays there
    ui.mouse_down((10.0, 18.0), now);
    ui.mouse_up((10.0, 18.0), now);
    assert_eq!(ui.tick(now), None);
    ui.focus_next(false);
    assert_eq!(ui.tick(now), None);
    ui.focus_next(true);
    assert_eq!(ui.tick(now), Some(HALF));

    // Windows says where the mouse is also when it did not move.
    let mut ui = shown(now);
    ui.mouse_moved(on(3), now);
    ui.focus_next(false);
    ui.tick(now);
    ui.mouse_moved(on(3), now);
    ui.tick(now + HALF);
    assert_eq!(rows(&ui, now + 2 * HALF)[0], 45);
    ui.mouse_moved(Some((11.0, 210.0)), now + HALF);
    ui.tick(now + HALF);
    assert_eq!(rows(&ui, now + 2 * HALF), []);
}

#[test]
fn none_comes_while_the_mouse_holds_something() {
    let now = Instant::now();
    let mut ui = shown(now);
    ui.mouse_down((10.0, 18.0), now);
    ui.mouse_moved(on(2), now);
    assert_eq!(ui.tick(now), None);
    ui.mouse_up((10.0, 114.0), now);
    assert_eq!(ui.tick(now), Some(HALF));
}

#[test]
fn a_mouse_that_only_shows_up_does_not_count() {
    let now = Instant::now();
    let mut ui = shown(now);
    ui.focus_next(false);
    ui.tick(now);
    ui.tick(now + HALF);
    let later = now + Duration::from_secs(1);
    let there = rows(&ui, later);
    assert!(!there.is_empty());
    // Another window went away, and the mouse was above this one all the time.
    ui.mouse_moved(on(3), later);
    ui.tick(later);
    assert_eq!(rows(&ui, later), there);
    ui.mouse_moved(Some((11.0, 210.0)), later);
    ui.tick(later);
    assert_eq!(rows(&ui, later), []);
}
