//! Draws buttons into a bitmap in memory and looks at the pixels.

use std::time::{Duration, Instant};

use parton::{Frame, Surface};
use parton_ui::{Button, Color, Group, Theme, Ui};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const WINDOW: u32 = 0x151518;
const FILL: u32 = 0x2E2E34;
const ACCENT: u32 = 0x5A85F8;

/// Without shadows, so all around a button is the colour of the window.
fn dark() -> Theme {
    Theme {
        main_shadows: Vec::new(),
        ..Theme::dark()
    }
}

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
    let (mut ui, now) = (Ui::new(dark()), Instant::now());
    for scale in [1.0, 1.5, 2.0] {
        let at = |units: f32| (units * scale) as u32;
        let mut widths = Vec::new();
        for text in ["Lưu", "Lưu thay đổi 保存"] {
            ui.show(Group::row().padding(20.0).with(Button::new(1, text)), now);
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

fn two() -> Group<u32> {
    let row = Group::row().padding(20.0).gap(30.0);
    row.with(Button::new(1, "Save").main())
        .with(Button::new(2, "Cancel"))
}

/// The buttons of [`two`], and a point on the left side of each.
fn shown(now: Instant) -> (Ui<u32>, (f32, f32), (f32, f32)) {
    let mut ui = Ui::new(dark());
    ui.set_size((240.0, 80.0), now);
    ui.show(two(), now);
    let side = |id| ui.area(&id).map(|area| (area.left + 4.0, 38.0)).unwrap();
    let (save, cancel) = (side(1), side(2));
    (ui, save, cancel)
}

/// Below the buttons.
const NOWHERE: (f32, f32) = (100.0, 70.0);

#[test]
fn the_main_button_stands_out() {
    let now = Instant::now();
    let (ui, _, cancel) = shown(now);
    let bitmap = picture(&ui, 1.0, now);
    assert_eq!(bitmap.pixel(24, 38), ACCENT);
    assert_eq!(bitmap.pixel(cancel.0 as u32, 38), FILL);
}

#[test]
fn a_click_goes_down_and_up_on_the_same_button() {
    let now = Instant::now();
    let (mut ui, save, cancel) = shown(now);
    assert!(ui.mouse_down(cancel, now));
    assert_eq!(ui.mouse_up(cancel, now), Some(2));
    // it can leave and come back
    ui.mouse_down(save, now);
    ui.mouse_moved(None, now);
    ui.mouse_moved(Some(NOWHERE), now);
    assert_eq!(ui.mouse_up(save, now), Some(1));

    assert!(!ui.mouse_down(NOWHERE, now));
    assert_eq!(ui.mouse_up(save, now), None);
    ui.mouse_down(save, now);
    assert_eq!(ui.mouse_up(cancel, now), None);
    ui.mouse_down(save, now);
    ui.mouse_lost(now);
    assert_eq!(ui.mouse_up(save, now), None);
}

#[test]
fn a_button_that_goes_away_is_not_clicked() {
    let now = Instant::now();
    let (mut ui, save, _) = shown(now);
    ui.mouse_down(save, now);
    // a new text does not disturb it
    ui.show(
        Group::row().padding(20.0).with(Button::new(1, "Saved")),
        now,
    );
    assert_eq!(ui.mouse_up(save, now), Some(1));

    ui.mouse_down(save, now);
    ui.show(Group::row(), now);
    ui.show(two(), now);
    assert_eq!(ui.mouse_up(save, now), None);
}

#[test]
fn it_lights_up_under_the_mouse_and_gets_smaller_when_held() {
    let start = Instant::now();
    let (mut ui, save, cancel) = shown(start);
    // the left edges of both, and the colour of the second
    let look = |ui: &Ui<u32>, now| {
        let bitmap = picture(ui, 1.0, now);
        let left = |from: u32| (from..240).find(|x| bitmap.pixel(*x, 38) != WINDOW);
        // the second one starts after some of the gap
        (
            left(0).unwrap(),
            left(cancel.0 as u32 - 20).unwrap(),
            bitmap.pixel(cancel.0 as u32, 38),
        )
    };
    let right = cancel.0 as u32 - 4;
    let later = |seconds| start + Duration::from_secs(seconds);
    ui.mouse_moved(Some(cancel), start);
    assert_eq!(look(&ui, later(5)), (20, right, 0x3A3A41));

    ui.mouse_down(save, later(5));
    let (left, other, color) = look(&ui, later(10));
    assert!((21..24).contains(&left), "{left}");
    assert_eq!((other, color), (right, FILL));

    // Now a click would do nothing, and both buttons show that.
    ui.mouse_moved(Some(cancel), later(10));
    assert_eq!(look(&ui, later(15)), (20, right, FILL));
    ui.mouse_up(cancel, later(15));
    assert_eq!(look(&ui, later(20)), (20, right, 0x3A3A41));
}

#[test]
fn it_asks_for_a_frame_only_when_something_changes() {
    let start = Instant::now();
    let later = start + Duration::from_secs(5);
    let (mut ui, _, cancel) = shown(start);
    assert!(ui.needs_frame());
    picture(&ui, 1.0, start);
    assert!(!ui.needs_frame());

    ui.set_size((240.0, 80.0), start);
    assert!(!ui.needs_frame());
    ui.mouse_moved(Some(cancel), start);
    assert!(ui.needs_frame());
    // Without animations in the settings of Windows, one frame is enough.
    picture(&ui, 1.0, start);
    assert_eq!(ui.needs_frame(), parton::animations_enabled());
    picture(&ui, 1.0, later);
    assert!(!ui.needs_frame());

    ui.mouse_moved(Some((cancel.0 + 1.0, cancel.1)), later);
    assert!(!ui.needs_frame());
    // It goes on being lit when the app shows the same again.
    ui.show(two(), later);
    assert_eq!(
        picture(&ui, 1.0, later).pixel(cancel.0 as u32, 38),
        0x3A3A41
    );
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
    let (mut ui, now) = (Ui::new(dark()), Instant::now());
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

    let mut ui = Ui::new(dark());
    ui.show(two(), now);
    ui.focus_next(true);
    assert_eq!(ui.press_focused(now), Some(2));
}

#[test]
fn a_key_clicks_the_button_with_the_focus() {
    let start = Instant::now();
    let (mut ui, save, _) = shown(start);
    assert_eq!(ui.press_focused(start), None);
    ui.focus_next(false);
    let rest = picture(&ui, 1.0, start).pixel(21, 38);
    assert_eq!(ui.press_focused(start), Some(1));
    assert!(ui.needs_frame());
    if parton::animations_enabled() {
        // it goes down and comes back by itself
        let soon = start + Duration::from_millis(50);
        assert_ne!(picture(&ui, 1.0, soon).pixel(21, 38), rest);
    }
    let later = start + Duration::from_secs(5);
    assert_eq!(picture(&ui, 1.0, later).pixel(21, 38), rest);

    // not twice at once
    ui.mouse_down(save, later);
    assert_eq!(ui.press_focused(later), None);
    ui.mouse_lost(later);

    // The focus does not wait for a button that went away.
    ui.show(Group::row(), later);
    ui.show(two(), later);
    assert_eq!(ui.press_focused(later), None);
}

#[test]
fn the_mouse_moves_the_focus_but_does_not_show_it() {
    let now = Instant::now();
    let (mut ui, _, cancel) = shown(now);
    ui.focus_next(false);
    ui.mouse_down(cancel, now);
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
    let now = Instant::now();
    let (mut ui, ..) = shown(now);
    ui.focus_next(false);
    picture(&ui, 1.0, now);
    ui.set_theme(dark(), now);
    assert!(!ui.needs_frame());

    let pink = Theme {
        accent: Color::rgb(0xFF80C0),
        border: Color::rgb(0xFFFFFF),
        button_height: 50.0,
        ..dark()
    };
    ui.set_theme(pink, now);
    assert!(ui.needs_frame());
    let bitmap = picture(&ui, 1.0, now);
    assert_eq!(bitmap.pixel(24, 60), 0xFF80C0);
    // the border is on the inside
    assert_eq!(bitmap.pixel(20, 45), 0xFFFFFF);
    assert_eq!(bitmap.pixel(19, 45), WINDOW);
    assert_eq!(ui.press_focused(now), Some(1));
}

#[test]
fn a_screen_reader_can_click_and_move_the_focus() {
    let (mut ui, now) = (Ui::new(dark()), Instant::now());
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
    ui.show(Group::row(), now);
    ui.show(two(), now);
    assert_eq!(ui.asked(1, click, now), None);
    assert_eq!(ui.asked(3, click, now), Some(1));
}

#[test]
fn an_edge_is_sharp_at_every_scale() {
    let now = Instant::now();
    let (mut ui, ..) = shown(now);
    ui.show(
        Group::row()
            .padding(21.0)
            .gap(9.0)
            .with(Button::new(1, "Save"))
            .with(Button::new(2, "Cancel")),
        now,
    );
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let bitmap = picture(&ui, scale, now);
        let colors: Vec<_> = (0..bitmap.width())
            // above the text, below the round corners
            .map(|x| bitmap.pixel(x, (36.0 * scale) as u32 - (4.0 * scale) as u32))
            .collect();
        let edges = colors.windows(2).filter(|two| two[0] != two[1]).count();
        assert_eq!(edges, 4, "at {scale}: {colors:06X?}");
    }
}
