//! A line that fills up.

use std::time::{Duration, Instant};

use parton::{Frame, Surface, animations_enabled};
use parton_ui::{Button, Color, Group, Label, Progress, Theme, Ui};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const DONE: u32 = 0x00FF00;
const LEFT: u32 = 0x202020;

/// Two of them, from 10 to 210, at 10 and at 26.
fn show(ui: &mut Ui<u32>, parts: [f32; 2], now: Instant) {
    let lines = parts.map(|part| Progress::new("Tải từ điển", part));
    let column = Group::column().gap(10.0).padding(10.0);
    let column = lines.into_iter().fold(column, Group::with);
    ui.show(column.with(Button::new(1, "Dừng")), now);
}

fn shown(parts: [f32; 2], now: Instant) -> Ui<u32> {
    let mut ui = Ui::new(Theme {
        accent: Color::rgb(DONE),
        track: Color::rgb(LEFT),
        ..Theme::dark()
    });
    ui.set_size((220.0, 100.0), now);
    show(&mut ui, parts, now);
    ui
}

/// How long the part is that is done, in both of them.
fn done(ui: &Ui<u32>, now: Instant) -> [u32; 2] {
    let bitmap = Bitmap::new(220, 100);
    let surface = Surface::new(96.0).unwrap();
    let draw = |frame: &Frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        unsafe { target.Clear(Some(&Default::default())) };
        ui.draw(frame, now)
    };
    bitmap.draw(&surface, draw).unwrap();
    let edges = [9, 10, 15, 16].map(|y| bitmap.pixel(100, y) != 0);
    assert_eq!(edges, [false, true, true, false]);
    [13, 29].map(|y| {
        let whole = (0..220).filter(|x| bitmap.pixel(*x, y) == DONE).count() as u32;
        // and one that is not whole at each of the round ends
        if whole > 0 { whole + 2 } else { 0 }
    })
}

#[test]
fn it_shows_how_much_is_done() {
    let now = Instant::now();
    assert_eq!(done(&shown([0.0, 1.0], now), now), [0, 200]);
    assert_eq!(done(&shown([-1.0, 7.0], now), now), [0, 200]);
    assert_eq!(done(&shown([f32::NAN, 0.001], now), now), [0, 6]);
    let half = done(&shown([0.5, 0.25], now), now);
    assert!(
        half[0].abs_diff(100) <= 1 && half[1].abs_diff(50) <= 1,
        "{half:?}"
    );
}

#[test]
fn it_moves_on_and_never_too_far() {
    let now = Instant::now();
    let mut ui = shown([0.2, 0.9], now);
    show(&mut ui, [0.6, 0.9], now);
    let end = now + Duration::from_secs(1);
    if animations_enabled() {
        let parts: Vec<_> = (0..40)
            .map(|frame| done(&ui, now + Duration::from_millis(frame * 10))[0])
            .collect();
        assert!(parts.is_sorted(), "{parts:?}");
        assert!(parts[0] < 45 && parts.iter().any(|part| (50..110).contains(part)));
        assert!(ui.needs_frame() || parts[39] >= 119);
    }
    let last = done(&ui, end);
    assert!(
        last[0].abs_diff(120) <= 1 && last[1].abs_diff(180) <= 1,
        "{last:?}"
    );
    assert!(!ui.needs_frame());
}

#[test]
fn a_new_label_does_not_mix_them_up() {
    let now = Instant::now();
    let mut ui = shown([0.2, 0.9], now);
    let column = Group::column().gap(10.0).padding(10.0);
    let column = column
        .with(Progress::new("Tải", 0.2))
        .with(Progress::new("Tải", 0.9));
    ui.show(column.with(Label::new("Xong một nửa")), now);
    let parts = done(&ui, now);
    assert!(
        parts[0].abs_diff(40) <= 1 && parts[1].abs_diff(180) <= 1,
        "{parts:?}"
    );
}

#[test]
fn the_mouse_and_the_keyboard_go_past_it() {
    let now = Instant::now();
    let mut ui = shown([0.5, 0.5], now);
    assert!(!ui.mouse_down((50.0, 12.0), now));
    ui.focus_next(false);
    assert_eq!(ui.press_focused(now), Some(1));
}

/// The left and the right end of what is lit up.
fn piece(ui: &Ui<u32>, now: Instant) -> Option<(usize, usize)> {
    let bitmap = Bitmap::new(220, 100);
    let surface = Surface::new(96.0).unwrap();
    bitmap.draw(&surface, |frame| ui.draw(frame, now)).unwrap();
    let lit = |x: &usize| bitmap.pixel(*x as _, 13) == DONE;
    Some(((0..220).find(lit)?, (0..220).rfind(lit)?))
}

fn endless(now: Instant) -> Ui<u32> {
    let mut ui = shown([0.0, 0.0], now);
    let line = Progress::endless("Đang tìm");
    ui.show(Group::column().padding(10.0).with(line), now);
    ui
}

#[test]
fn one_without_an_end_goes_round_and_sleeps_between_two_steps() {
    let mut now = Instant::now();
    let mut ui = endless(now);
    let (mut places, mut steps) = (Vec::new(), 0);
    let end = now + Duration::from_secs(4);
    while now < end {
        let wait = ui.tick(now);
        if ui.needs_frame() {
            places.extend(piece(&ui, now));
            assert!(!ui.needs_frame(), "it wants a frame at once");
            steps += 1;
        }
        let Some(wait) = wait else { break };
        assert!(wait > Duration::from_millis(5), "{wait:?}");
        now += wait;
    }
    assert!(places.iter().all(|place| place.0 >= 10 && place.1 < 210));
    if !animations_enabled() {
        assert_eq!((steps, places.len()), (1, 1));
        return;
    }
    assert!(now >= end && (60..=250).contains(&steps), "{steps} steps");
    let back = places.windows(2).filter(|two| two[1].1 < two[0].1).count();
    assert!((1..=4).contains(&back), "{back} times round");
    assert!(places.iter().any(|place| place.0 < 20));
    assert!(places.iter().any(|place| place.1 > 200));
}

#[test]
fn one_that_is_scrolled_away_costs_nothing() {
    let now = Instant::now();
    let mut ui = shown([0.0, 0.0], now);
    let rows = (0..20).map(|_| Label::new("Một dòng"));
    let rows = rows.fold(Group::column(), Group::with);
    let all = rows.with(Progress::endless("Đang tìm")).scroll(5);
    ui.show(all, now);
    ui.tick(now);
    piece(&ui, now);
    assert_eq!(ui.tick(now + Duration::from_secs(1)), None);
    assert!(!ui.needs_frame());
}
