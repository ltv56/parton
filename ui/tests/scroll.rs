use std::time::{Duration, Instant};

use parton::{Frame, Surface};
use parton_ui::{Button, Color, Group, Key, Theme, Ui};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const LIST: u32 = 100;
const TOP: u32 = 101;
const BOTTOM: u32 = 102;
const SECOND: Duration = Duration::from_secs(1);

/// The buttons from 0 up, with no space between.
fn list(count: u32) -> Group<u32> {
    let list = Group::column().gap(0.0);
    (0..count).fold(list, |list, id| list.with(Button::new(id, "Nút")))
}

/// A list between two buttons, in a window of 300 x 300. A button is 36 high.
fn content(count: u32) -> Group<u32> {
    Group::column()
        .gap(0.0)
        .with(Button::new(TOP, "Trên"))
        .with(list(count).scroll(LIST))
        .with(Button::new(BOTTOM, "Dưới"))
}

fn window(content: Group<u32>, now: Instant) -> Ui<u32> {
    let mut ui = Ui::new(Theme {
        button_height: 36.0,
        ..Theme::light()
    });
    ui.set_size((300.0, 300.0), now);
    ui.show(content, now);
    ui.mouse_moved(Some((10.0, 150.0)), now);
    ui
}

fn top(ui: &Ui<u32>, id: u32) -> f32 {
    ui.area(&id).unwrap().top
}

/// Turns the wheel and waits until all stands still.
fn wheel(ui: &mut Ui<u32>, turned: i16, now: &mut Instant) -> bool {
    let turned = ui.mouse_wheel(turned, *now);
    *now += SECOND;
    ui.tick(*now);
    turned
}

fn click(ui: &mut Ui<u32>, y: f32, now: Instant) -> Option<u32> {
    ui.mouse_down((10.0, y), now);
    ui.mouse_up((10.0, y), now)
}

#[test]
fn it_takes_the_height_that_is_left() {
    let now = Instant::now();
    for count in [0, 2, 20] {
        let ui = window(content(count), now);
        assert_eq!((top(&ui, TOP), top(&ui, BOTTOM)), (0.0, 264.0), "{count}");
    }
    // also further down
    let deep = Group::column().with(Group::row().with(Group::column().with(content(20))));
    let ui = window(deep, now);
    assert_eq!((top(&ui, TOP), top(&ui, BOTTOM)), (0.0, 264.0));
    let next = Group::row()
        .with(content(20))
        .with(Button::new(200, "Phải"));
    let ui = window(next, now);
    assert_eq!((top(&ui, TOP), top(&ui, BOTTOM)), (0.0, 264.0));
    assert!(ui.area(&200).unwrap().left >= ui.area(&0).unwrap().right);
}

#[test]
fn the_wheel_moves_what_is_in_it() {
    let mut now = Instant::now();
    let mut ui = window(content(20), now);
    assert!(!wheel(&mut ui, 120, &mut now), "it is at the top");
    assert_eq!(top(&ui, 0), 36.0);
    assert!(wheel(&mut ui, -120, &mut now));
    let step = 36.0 - top(&ui, 0);
    assert!(step > 0.0);
    assert_eq!((top(&ui, TOP), top(&ui, BOTTOM)), (0.0, 264.0));
    assert!(wheel(&mut ui, 120, &mut now));
    assert_eq!(top(&ui, 0), 36.0);
    // a touchpad
    for _ in 0..4 {
        ui.mouse_wheel(-30, now);
    }
    assert_eq!(top(&ui, 0), 36.0 - step);
    for _ in 0..40 {
        wheel(&mut ui, -120, &mut now);
    }
    assert_eq!(ui.area(&19).unwrap().bottom, 264.0);
    assert!(!wheel(&mut ui, -120, &mut now), "it is at the end");
    // It is not under the mouse.
    ui.mouse_moved(Some((10.0, 10.0)), now);
    assert!(!wheel(&mut ui, 120, &mut now));
    ui.mouse_moved(None, now);
    assert!(!wheel(&mut ui, 120, &mut now));
    assert_eq!(ui.area(&19).unwrap().bottom, 264.0);
}

#[test]
fn nothing_to_scroll_stays_where_it_is() {
    let mut now = Instant::now();
    let mut ui = window(content(3), now);
    assert!(!wheel(&mut ui, -120, &mut now));
    assert_eq!(top(&ui, 0), 36.0);
}

#[test]
fn it_glides_there_and_asks_for_frames() {
    let shown = Instant::now();
    let mut ui = window(content(20), shown);
    let start = shown + SECOND;
    draw(&mut ui, start);
    assert!(!ui.needs_frame());
    ui.mouse_wheel(-120, start);
    let mut places = vec![top(&ui, 0)];
    let mut waits = Vec::new();
    for frame in 1..=40 {
        let now = start + Duration::from_millis(8) * frame;
        ui.tick(now);
        places.push(top(&ui, 0));
        draw(&mut ui, now);
        waits.push(!ui.needs_frame());
    }
    let last = places[places.len() - 1];
    let on_its_way = places[1..].iter().zip(waits).filter(|(at, _)| **at != last);
    assert!(on_its_way.map(|(_, waits)| waits).all(|waits| !waits));
    assert!(!ui.needs_frame());
    assert!(places.is_sorted_by(|a, b| a >= b), "{places:?}");
    let mut different = places.clone();
    different.dedup();
    assert!(different.len() == 2 || different.len() > 10, "{places:?}");
}

#[test]
fn the_mouse_reaches_only_what_is_seen() {
    let mut now = Instant::now();
    let mut ui = window(content(20), now);
    // The list goes on below both of them.
    assert_eq!(click(&mut ui, 280.0, now), Some(BOTTOM));
    assert_eq!(click(&mut ui, 40.0, now), Some(0));
    for _ in 0..40 {
        wheel(&mut ui, -120, &mut now);
    }
    assert_eq!(click(&mut ui, 10.0, now), Some(TOP));
    assert_eq!(click(&mut ui, 260.0, now), Some(19));
}

#[test]
fn what_comes_under_the_mouse_lights_up() {
    let mut now = Instant::now();
    let mut ui = window(content(20), now);
    ui.set_theme(two_colours(), now);
    let lit = |ui: &mut Ui<u32>, now: Instant| {
        ui.tick(now);
        let picture = draw(ui, now + SECOND);
        let lit = |id: &u32| picture.pixel(3, middle(ui, *id) as u32) == 0x00FF00;
        let seen = (0..20).filter(|id| (36.0..264.0).contains(&middle(ui, *id)));
        seen.filter(lit).collect::<Vec<_>>()
    };
    let before = lit(&mut ui, now);
    assert_eq!(before.len(), 1);
    ui.mouse_wheel(-240, now);
    now += SECOND;
    let after = lit(&mut ui, now);
    assert_eq!(after.len(), 1);
    assert!(after[0] > before[0], "{before:?} {after:?}");
}

#[test]
fn it_is_cut_off_at_its_edges() {
    let mut now = Instant::now();
    let empty = Group::column().with(Group::column().padding(36.0).with(list(20).scroll(LIST)));
    let mut ui = window(empty, now);
    ui.mouse_moved(Some((40.0, 150.0)), now);
    ui.set_theme(two_colours(), now);
    for _ in 0..2 {
        let picture = draw(&mut ui, now);
        let inside = |y| picture.pixel(40, y) != 0;
        assert!(!inside(34) && !inside(266));
        assert!((40..=260).all(inside));
        assert!(wheel(&mut ui, -30, &mut now));
    }
}

#[test]
fn it_stays_there_when_the_app_shows_it_again() {
    let mut now = Instant::now();
    let mut ui = window(content(20), now);
    wheel(&mut ui, -120, &mut now);
    let there = top(&ui, 0);
    ui.show(content(30), now);
    assert_eq!(top(&ui, 0), there);
    // on its way
    ui.mouse_wheel(-120, now);
    ui.show(content(30), now);
    ui.tick(now + SECOND);
    assert!(top(&ui, 0) < there);
    // too little is left
    ui.show(content(7), now);
    assert_eq!(ui.area(&6).unwrap().bottom, 264.0);
    ui.show(content(2), now);
    assert_eq!(top(&ui, 0), 36.0);
    ui.show(content(20), now);
    assert_eq!(top(&ui, 0), 36.0);
}

#[test]
fn a_larger_window_shows_more_of_it() {
    let mut now = Instant::now();
    let mut ui = window(content(10), now);
    for _ in 0..40 {
        wheel(&mut ui, -120, &mut now);
    }
    ui.set_size((300.0, 372.0), now);
    assert_eq!(ui.area(&9).unwrap().bottom, 336.0);
    ui.set_size((300.0, 40.0), now);
    draw(&mut ui, now);
    ui.set_size((300.0, 500.0), now);
    assert_eq!(top(&ui, 0), 36.0);
}

#[test]
fn one_in_another_shows_all_of_it() {
    let mut now = Instant::now();
    let outer = Group::column().with(content(20)).scroll(LIST + 50);
    let mut ui = window(outer, now);
    assert_eq!(top(&ui, BOTTOM), 21.0 * 36.0);
    assert!(wheel(&mut ui, -120, &mut now));
    // the outer one moves, and both know where it is
    let step = -top(&ui, TOP);
    assert!(step > 0.0);
    assert_eq!(top(&ui, 0), 36.0 - step);
    let first = click(&mut ui, 10.0, now).unwrap();
    assert!(ui.area(&first).unwrap().contains((10.0, 10.0)));

    let outer = Group::column().gap(0.0).with(content(20)).scroll(LIST + 50);
    let below = Group::column().gap(0.0).with(outer);
    let mut ui = window(below.with(Button::new(200, "Dưới cùng")), now);
    assert_eq!(click(&mut ui, 280.0, now), Some(200));
}

#[test]
fn two_share_the_height() {
    let now = Instant::now();
    let two = Group::column().gap(0.0).with(list(20).scroll(LIST));
    let other = (20..40).fold(Group::column().gap(0.0), |list, id| {
        list.with(Button::new(id, "Nút"))
    });
    let ui = window(two.with(other.scroll(LIST + 50)), now);
    assert_eq!((top(&ui, 0), top(&ui, 20)), (0.0, 150.0));
}

#[test]
fn a_card_stays_and_its_content_moves() {
    let mut now = Instant::now();
    let card = list(20).card().padding(8.0).scroll(LIST);
    let mut ui = window(Group::column().padding(36.0).with(card), now);
    ui.mouse_moved(Some((40.0, 150.0)), now);
    let theme = Theme {
        card: Color::rgb(0xFF0000),
        card_shine: Color::rgb(0).with_alpha(0.0),
        card_shadows: Vec::new(),
        ..two_colours()
    };
    ui.set_theme(theme, now);
    for _ in 0..3 {
        let picture = draw(&mut ui, now);
        assert_eq!(picture.pixel(38, 60), 0xFF0000);
        assert_eq!(picture.pixel(38, 240), 0xFF0000);
        assert_eq!(picture.pixel(150, 34), 0);
        assert_eq!(picture.pixel(150, 266), 0);
        assert!(wheel(&mut ui, -120, &mut now));
    }
}

fn middle(ui: &Ui<u32>, id: u32) -> f32 {
    let area = ui.area(&id).unwrap();
    (area.top + area.bottom) / 2.0
}

/// Buttons are blue, and green under the mouse.
fn two_colours() -> Theme {
    Theme {
        button_height: 36.0,
        button_radius: 0.0,
        fill: Color::rgb(0x0000FF),
        on_fill: Color::rgb(0x0000FF),
        fill_hover: Color::rgb(0x00FF00),
        on_fill_hover: Color::rgb(0x00FF00),
        ..Theme::light()
    }
}

/// On black.
fn draw(ui: &mut Ui<u32>, now: Instant) -> Bitmap {
    let bitmap = Bitmap::new(300, 300);
    let surface = Surface::new(96.0).unwrap();
    let paint = |frame: &Frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        unsafe { target.Clear(Some(&Default::default())) };
        ui.draw(frame, now)
    };
    bitmap.draw(&surface, paint).unwrap();
    bitmap
}

/// Where the bar shows its thumb, as the first and the last line of pixels.
fn thumb(ui: &mut Ui<u32>, now: Instant) -> Option<(u32, u32)> {
    let picture = draw(ui, now);
    let lines = (36..264).filter(|y| picture.pixel(294, *y) != 0);
    let lines: Vec<_> = lines.collect();
    Some((*lines.first()?, *lines.last()?))
}

/// The text is white, so the thumb shows on black.
fn with_bar(count: u32, now: Instant) -> Ui<u32> {
    let mut ui = window(content(count), now);
    ui.set_theme(
        Theme {
            button_height: 36.0,
            ..Theme::dark()
        },
        now,
    );
    ui
}

#[test]
fn a_bar_shows_how_far_it_is() {
    let mut now = Instant::now();
    assert_eq!(thumb(&mut with_bar(3, now), now), None);
    let mut ui = with_bar(20, now);
    let (top, bottom) = thumb(&mut ui, now).unwrap();
    assert!((38..=40).contains(&top), "{top}");
    // it sees 228 of 720
    assert!((60..=80).contains(&(bottom - top)), "{top} {bottom}");
    for _ in 0..40 {
        wheel(&mut ui, -120, &mut now);
    }
    let end = thumb(&mut ui, now).unwrap();
    assert!((259..=261).contains(&end.1), "{end:?}");
    let long = thumb(&mut with_bar(2000, now), now).unwrap();
    assert!(long.1 - long.0 >= 30, "{long:?}");
}

#[test]
fn the_mouse_can_take_the_bar() {
    let now = Instant::now();
    let mut ui = with_bar(20, now);
    let (start, end) = thumb(&mut ui, now).unwrap();
    assert!(ui.mouse_down((294.0, start as f32 + 10.0), now));
    assert_eq!(top(&ui, 0), 36.0);
    // It stays on it when the mouse goes to the side, and nothing else lights up or gets clicked.
    ui.mouse_moved(Some((100.0, start as f32 + 60.0)), now);
    let moved = thumb(&mut ui, now).unwrap();
    assert!((49..=51).contains(&(moved.0 - start)), "{moved:?}");
    assert_eq!(moved.1 - moved.0, end - start);
    ui.mouse_moved(Some((100.0, 900.0)), now);
    assert_eq!(ui.area(&19).unwrap().bottom, 264.0);
    assert_eq!(ui.mouse_up((100.0, 100.0), now), None);
    let there = top(&ui, 0);
    ui.mouse_moved(Some((100.0, 200.0)), now);
    assert_eq!(top(&ui, 0), there);
    // another window took the mouse
    let (start, _) = thumb(&mut ui, now).unwrap();
    ui.mouse_down((294.0, start as f32 + 1.0), now);
    ui.mouse_lost(now);
    ui.mouse_moved(Some((294.0, 250.0)), now);
    assert_eq!(top(&ui, 0), there);
}

#[test]
fn a_click_beside_the_thumb_goes_on_by_a_page() {
    let now = Instant::now();
    let mut ui = with_bar(20, now);
    assert!(ui.mouse_down((294.0, 250.0), now));
    assert_eq!(ui.mouse_up((294.0, 250.0), now), None);
    ui.tick(now + SECOND);
    assert_eq!(top(&ui, 0), 36.0 - 228.0);
    ui.mouse_down((294.0, 40.0), now + SECOND);
    ui.mouse_up((294.0, 40.0), now + SECOND);
    ui.tick(now + 2 * SECOND);
    assert_eq!(top(&ui, 0), 36.0);
}

#[test]
fn nothing_is_under_the_bar() {
    let now = Instant::now();
    let wide = || {
        Group::row()
            .with(Group::column().fill())
            .with(Button::new(0, "Nút"))
    };
    for (padding, right) in [(0.0, 288.0), (20.0, 280.0)] {
        let list = Group::column().padding(padding).with(wide()).scroll(LIST);
        let ui = window(Group::column().with(list), now);
        assert_eq!(ui.area(&0).unwrap().right, right);
    }
}

#[test]
fn only_the_bar_lights_up_while_the_mouse_has_it() {
    let now = Instant::now();
    let mut ui = window(content(20), now);
    ui.set_theme(two_colours(), now);
    ui.mouse_moved(None, now);
    let colours = |ui: &mut Ui<u32>| {
        let picture = draw(ui, now + SECOND);
        (picture.pixel(3, 150), picture.pixel(294, 50))
    };
    let (blue, faint) = colours(&mut ui);
    ui.mouse_moved(Some((294.0, 50.0)), now);
    assert!(ui.needs_frame());
    let (_, lit) = colours(&mut ui);
    assert_ne!(lit, faint);
    ui.mouse_down((294.0, 50.0), now);
    ui.mouse_moved(Some((3.0, 50.0)), now);
    assert_eq!(colours(&mut ui), (blue, lit));
    let first = ui.area(&0).unwrap();
    ui.mouse_moved(Some((3.0, first.top + 1.0)), now);
    assert_eq!(draw(&mut ui, now + SECOND).pixel(3, 40), blue);
    ui.mouse_up((3.0, 50.0), now);
    assert_eq!(colours(&mut ui).1, faint);
    assert_ne!(draw(&mut ui, now + SECOND).pixel(3, 50), blue);
}

/// All of a button can be seen, and the line around it.
fn is_seen(ui: &Ui<u32>, id: u32) -> bool {
    let area = ui.area(&id).unwrap();
    area.top >= 36.0 + 7.9 && area.bottom <= 264.0 - 7.9
}

#[test]
fn it_goes_to_what_has_the_keyboard() {
    let mut now = Instant::now();
    let padded = list(20).padding(8.0).scroll(LIST);
    let content = Group::column().gap(0.0).with(Button::new(TOP, "Trên"));
    let content = content.with(padded).with(Button::new(BOTTOM, "Dưới"));
    let mut ui = window(content, now);
    let mut step = |ui: &mut Ui<u32>, back| {
        ui.focus_next(back);
        now += SECOND;
        ui.tick(now);
        let there = ui.press_focused(now);
        ui.tick(now + SECOND);
        there.unwrap()
    };
    assert_eq!(step(&mut ui, false), TOP);
    for id in 0..20 {
        let before = top(&ui, id);
        let was_seen = is_seen(&ui, id);
        assert_eq!(step(&mut ui, false), id);
        assert!(is_seen(&ui, id), "{id} {}", top(&ui, id));
        assert!(!was_seen || top(&ui, id) == before, "{id} was seen already");
    }
    assert_eq!(step(&mut ui, false), BOTTOM);
    for id in (0..20).rev() {
        assert_eq!(step(&mut ui, true), id);
        assert!(is_seen(&ui, id), "{id}");
    }
    // One that is cut off stays so when the mouse clicks it.
    ui.mouse_wheel(-30, now);
    let there = top(&ui, 0);
    let cut = click(&mut ui, 37.0, now).unwrap();
    assert!(top(&ui, cut) < 36.0);
    ui.tick(now);
    ui.tick(now + SECOND);
    assert_eq!(top(&ui, 0), there);
}

#[test]
fn it_goes_to_the_focus_through_one_in_another() {
    let now = Instant::now();
    let outer = Group::column()
        .padding(8.0)
        .with(content(20))
        .scroll(LIST + 50);
    let mut ui = window(outer, now);
    ui.focus_next(true);
    ui.tick(now);
    ui.tick(now + SECOND);
    let area = ui.area(&BOTTOM).unwrap();
    assert!(area.bottom <= 296.0 && area.top > 200.0, "{area:?}");
}

#[test]
fn keys_scroll_what_the_control_does_not_use() {
    let mut now = Instant::now();
    let mut ui = window(content(20), now);
    let mut key = |ui: &mut Ui<u32>, key| {
        assert_eq!(ui.key(key), None);
        now += 10 * SECOND;
        ui.tick(now);
        36.0 - top(ui, 0)
    };
    for focus in 0..3 {
        // on nothing, on a button outside, and on one inside
        if focus > 0 {
            ui.focus_next(false);
        }
        assert_eq!(key(&mut ui, Key::Home), 0.0);
        let line = key(&mut ui, Key::Down);
        assert!((10.0..100.0).contains(&line), "{line}");
        let page = key(&mut ui, Key::PageDown) - line;
        assert!((150.0..228.0).contains(&page), "{page}");
        assert_eq!(key(&mut ui, Key::PageUp), line);
        assert_eq!(key(&mut ui, Key::Right), line);
        assert_eq!(key(&mut ui, Key::Up), 0.0);
        assert_eq!(key(&mut ui, Key::End), 720.0 - 228.0);
        assert_eq!(key(&mut ui, Key::PageDown), 720.0 - 228.0);
    }
}
