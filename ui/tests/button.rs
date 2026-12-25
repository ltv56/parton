//! Draws buttons into a bitmap in memory and looks at the pixels.

use std::time::{Duration, Instant};

use parton::{Frame, Surface};
use parton_ui::{Button, Color, Theme, Ui};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const WINDOW: u32 = 0x151518;
const FILL: u32 = 0x2E2E34;
const ACCENT: u32 = 0x5A85F8;

fn clear(frame: &Frame) {
    let part = |shift: u32| ((WINDOW >> shift) & 0xFF) as f32 / 255.0;
    let color = D2D1_COLOR_F {
        r: part(16),
        g: part(8),
        b: part(0),
        a: 1.0,
    };
    let target: &ID2D1DCRenderTarget = frame.as_interface();
    unsafe { target.Clear(Some(&color)) };
}

/// What the buttons look like at `scale`, 1.0 for 100%.
fn picture(ui: &Ui<u32>, scale: f32, now: Instant) -> Bitmap {
    let bitmap = Bitmap::new((240.0 * scale) as u32, (80.0 * scale) as u32);
    let surface = Surface::new(96.0 * scale).unwrap();
    let draw = |frame: &Frame| {
        clear(frame);
        ui.draw(frame, now)
    };
    bitmap.draw(&surface, draw).unwrap();
    bitmap
}

/// The first and the last column in a row that `wanted` is true for.
fn columns(
    bitmap: &Bitmap,
    rows: std::ops::Range<u32>,
    wanted: impl Fn(u32) -> bool,
) -> (u32, u32) {
    let has = |x: &u32| rows.clone().any(|y| wanted(bitmap.pixel(*x, y)));
    let mut all = (0..bitmap.width()).filter(has);
    let first = all.next().expect("nothing like that in these rows");
    (first, all.last().unwrap_or(first))
}

#[test]
fn a_button_is_round_and_as_wide_as_its_text() {
    let (mut ui, now) = (Ui::new(Theme::dark()), Instant::now());
    for scale in [1.0, 1.5, 2.0] {
        let at = |units: f32| (units * scale) as u32;
        let mut widths = Vec::new();
        for text in ["Lưu", "Lưu thay đổi 保存"] {
            ui.show([Button::new(1, text, (20.0, 20.0))], now);
            let bitmap = picture(&ui, scale, now);
            // the corner is cut off, the middle of the left side is not
            assert_eq!(bitmap.pixel(at(20.0), at(20.0)), WINDOW);
            assert_eq!(bitmap.pixel(at(21.0), at(38.0)), FILL);
            assert_eq!(bitmap.pixel(at(30.0), at(19.0)), WINDOW);
            assert_eq!(bitmap.pixel(at(30.0), at(57.0)), WINDOW);

            let rows = at(26.0)..at(50.0);
            let (left, right) = columns(&bitmap, rows.clone(), |pixel| pixel != WINDOW);
            let (first, last) = columns(&bitmap, rows, |pixel| pixel & 0xFF > 0x90);
            // letters have some room of their own on their sides
            let (before, after) = (first - left, right - last);
            assert!(
                before.abs_diff(after) <= at(3.0),
                "{text}: {before}, {after}"
            );
            widths.push(right - left);
        }
        assert!(widths[1] > 2 * widths[0], "{widths:?}");
    }
}

fn two() -> [Button<u32>; 2] {
    [
        Button::new(1, "Save", (10.0, 20.0)).main(),
        Button::new(2, "Cancel", (110.0, 20.0)),
    ]
}

/// On the left side of the buttons of [`two`], and next to them.
const SAVE: (f32, f32) = (14.0, 38.0);
const CANCEL: (f32, f32) = (114.0, 38.0);
const NOWHERE: (f32, f32) = (100.0, 70.0);

#[test]
fn the_main_button_stands_out() {
    let (mut ui, now) = (Ui::new(Theme::dark()), Instant::now());
    ui.show(two(), now);
    let bitmap = picture(&ui, 1.0, now);
    assert_eq!(bitmap.pixel(14, 38), ACCENT);
    assert_eq!(bitmap.pixel(114, 38), FILL);
}

#[test]
fn a_click_goes_down_and_up_on_the_same_button() {
    let (mut ui, now) = (Ui::new(Theme::dark()), Instant::now());
    ui.show(two(), now);
    assert!(ui.mouse_down(CANCEL, now));
    assert_eq!(ui.mouse_up(CANCEL, now), Some(2));
    // it can leave and come back
    ui.mouse_down(SAVE, now);
    ui.mouse_moved(None, now);
    ui.mouse_moved(Some(NOWHERE), now);
    assert_eq!(ui.mouse_up(SAVE, now), Some(1));

    assert!(!ui.mouse_down(NOWHERE, now));
    assert_eq!(ui.mouse_up(SAVE, now), None);
    ui.mouse_down(SAVE, now);
    assert_eq!(ui.mouse_up(CANCEL, now), None);
    ui.mouse_down(SAVE, now);
    ui.mouse_lost(now);
    assert_eq!(ui.mouse_up(SAVE, now), None);
}

#[test]
fn a_button_that_goes_away_is_not_clicked() {
    let (mut ui, now) = (Ui::new(Theme::dark()), Instant::now());
    ui.show(two(), now);
    ui.mouse_down(SAVE, now);
    // a new text does not disturb it
    ui.show([Button::new(1, "Saved", (10.0, 20.0))], now);
    assert_eq!(ui.mouse_up(SAVE, now), Some(1));

    ui.mouse_down(SAVE, now);
    ui.show([], now);
    ui.show(two(), now);
    assert_eq!(ui.mouse_up(SAVE, now), None);
}

#[test]
fn of_two_on_the_same_place_the_last_one_is_clicked() {
    let (mut ui, now) = (Ui::new(Theme::dark()), Instant::now());
    let at = (10.0, 20.0);
    ui.show(
        [Button::new(1, "Below", at), Button::new(2, "Above", at)],
        now,
    );
    ui.mouse_down(SAVE, now);
    assert_eq!(ui.mouse_up(SAVE, now), Some(2));
}

#[test]
fn it_lights_up_under_the_mouse_and_gets_smaller_when_held() {
    let (mut ui, start) = (Ui::new(Theme::dark()), Instant::now());
    ui.show(two(), start);
    // the left edges of both, and the colour of the second
    let look = |ui: &Ui<u32>, now| {
        let bitmap = picture(ui, 1.0, now);
        let left = |from: u32| (from..240).find(|x| bitmap.pixel(*x, 38) != WINDOW);
        (left(0).unwrap(), left(100).unwrap(), bitmap.pixel(114, 38))
    };
    let later = |seconds| start + Duration::from_secs(seconds);
    ui.mouse_moved(Some(CANCEL), start);
    assert_eq!(look(&ui, later(5)), (10, 110, 0x3A3A41));

    ui.mouse_down(SAVE, later(5));
    let (left, other, color) = look(&ui, later(10));
    assert!((11..14).contains(&left), "{left}");
    assert_eq!((other, color), (110, FILL));

    // Now a click would do nothing, and both buttons show that.
    ui.mouse_moved(Some(CANCEL), later(10));
    assert_eq!(look(&ui, later(15)), (10, 110, FILL));
    ui.mouse_up(CANCEL, later(15));
    assert_eq!(look(&ui, later(20)), (10, 110, 0x3A3A41));
}

#[test]
fn it_asks_for_a_frame_only_when_something_changes() {
    let (mut ui, start) = (Ui::new(Theme::dark()), Instant::now());
    let later = start + Duration::from_secs(5);
    ui.show(two(), start);
    assert!(ui.needs_frame());
    picture(&ui, 1.0, start);
    assert!(!ui.needs_frame());

    ui.mouse_moved(Some(CANCEL), start);
    assert!(ui.needs_frame());
    // Without animations in the settings of Windows, one frame is enough.
    picture(&ui, 1.0, start);
    assert_eq!(ui.needs_frame(), parton::animations_enabled());
    picture(&ui, 1.0, later);
    assert!(!ui.needs_frame());

    ui.mouse_moved(Some((CANCEL.0 + 1.0, CANCEL.1)), later);
    assert!(!ui.needs_frame());
    // It goes on being lit when the app shows the same again.
    ui.show(two(), later);
    assert_eq!(picture(&ui, 1.0, later).pixel(114, 38), 0x3A3A41);
    assert!(!ui.needs_frame());
}

/// Above the main button of [`two`] and above the other one, where the line of the focus goes.
fn focus_lines(ui: &Ui<u32>, now: Instant) -> (bool, bool) {
    let bitmap = picture(ui, 1.0, now);
    (
        bitmap.pixel(30, 17) != WINDOW,
        bitmap.pixel(130, 17) != WINDOW,
    )
}

#[test]
fn tab_goes_around_and_shows_where_it_is() {
    let (mut ui, now) = (Ui::new(Theme::dark()), Instant::now());
    ui.focus_next(false);
    assert_eq!(ui.press_focused(now), None);
    ui.show(two(), now);
    assert_eq!(focus_lines(&ui, now), (false, false));
    ui.focus_next(false);
    assert!(ui.needs_frame());
    assert_eq!(focus_lines(&ui, now), (true, false));
    ui.focus_next(false);
    assert_eq!(focus_lines(&ui, now), (false, true));
    ui.focus_next(false);
    assert_eq!(focus_lines(&ui, now), (true, false));
    ui.focus_next(true);
    assert_eq!(focus_lines(&ui, now), (false, true));

    let mut ui = Ui::new(Theme::dark());
    ui.show(two(), now);
    ui.focus_next(true);
    assert_eq!(ui.press_focused(now), Some(2));
}

#[test]
fn a_key_clicks_the_button_with_the_focus() {
    let (mut ui, start) = (Ui::new(Theme::dark()), Instant::now());
    ui.show(two(), start);
    assert_eq!(ui.press_focused(start), None);
    ui.focus_next(false);
    let rest = picture(&ui, 1.0, start).pixel(11, 38);
    assert_eq!(ui.press_focused(start), Some(1));
    assert!(ui.needs_frame());
    if parton::animations_enabled() {
        // it goes down and comes back by itself
        let soon = start + Duration::from_millis(50);
        assert_ne!(picture(&ui, 1.0, soon).pixel(11, 38), rest);
    }
    let later = start + Duration::from_secs(5);
    assert_eq!(picture(&ui, 1.0, later).pixel(11, 38), rest);

    // not twice at once
    ui.mouse_down(SAVE, later);
    assert_eq!(ui.press_focused(later), None);
    ui.mouse_lost(later);

    // The focus does not wait for a button that went away.
    ui.show([], later);
    ui.show(two(), later);
    assert_eq!(ui.press_focused(later), None);
}

#[test]
fn the_mouse_moves_the_focus_but_does_not_show_it() {
    let (mut ui, now) = (Ui::new(Theme::dark()), Instant::now());
    ui.show(two(), now);
    ui.focus_next(false);
    ui.mouse_down(CANCEL, now);
    ui.mouse_lost(now);
    assert_eq!(focus_lines(&ui, now), (false, false));
    // beside the buttons, it stays where it is
    ui.mouse_down(NOWHERE, now);
    assert_eq!(ui.press_focused(now), Some(2));
    assert_eq!(
        focus_lines(&ui, now + Duration::from_secs(5)),
        (false, true)
    );
}

#[test]
fn another_theme_changes_the_colors_and_keeps_the_rest() {
    let (mut ui, now) = (Ui::new(Theme::dark()), Instant::now());
    ui.show(two(), now);
    ui.focus_next(false);
    picture(&ui, 1.0, now);
    ui.set_theme(Theme::dark(), now);
    assert!(!ui.needs_frame());

    let pink = Theme {
        accent: Color::rgb(0xFF80C0),
        border: Color::rgb(0xFFFFFF),
        button_height: 50.0,
        ..Theme::dark()
    };
    ui.set_theme(pink, now);
    assert!(ui.needs_frame());
    let bitmap = picture(&ui, 1.0, now);
    assert_eq!(bitmap.pixel(14, 60), 0xFF80C0);
    // the border is on the inside
    assert_eq!(bitmap.pixel(10, 45), 0xFFFFFF);
    assert_eq!(bitmap.pixel(9, 45), WINDOW);
    assert_eq!(ui.press_focused(now), Some(1));
}

#[test]
fn a_screen_reader_can_click_and_move_the_focus() {
    let (mut ui, now) = (Ui::new(Theme::dark()), Instant::now());
    let (click, focus) = (0, 1);
    ui.show(two(), now);
    assert_eq!(ui.asked(2, click, now), Some(2));
    assert_eq!(
        focus_lines(&ui, now + Duration::from_secs(5)),
        (false, true)
    );
    assert_eq!(ui.asked(1, focus, now), None);
    assert_eq!(ui.press_focused(now), Some(1));
    assert_eq!(ui.asked(2, 7, now), None);

    // It asked for a button that is gone by now, and gets no other one.
    ui.show([], now);
    ui.show(two(), now);
    assert_eq!(ui.asked(1, click, now), None);
    assert_eq!(ui.asked(3, click, now), Some(1));
}
