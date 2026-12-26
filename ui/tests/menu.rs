//! A menu: how it opens, and what the user chooses. Its window has tests of its own.

use std::time::{Duration, Instant};

use parton_ui::{Button, Group, Key, Menu, Theme, Ui};

const LANGUAGES: [&str; 4] = ["English", "Tiếng Việt", "日本語", "中文"];

fn menu(chosen: usize) -> Menu<u32> {
    let menu = Menu::new(1, "Ngôn ngữ", Some(chosen));
    LANGUAGES.iter().fold(menu, |menu, text| menu.choice(*text))
}

fn show(ui: &mut Ui<u32>, menu: Menu<u32>, now: Instant) {
    let column = Group::column().gap(20.0);
    ui.show(column.with(menu).with(Button::new(2, "Lưu")), now);
}

fn shown(menu: Menu<u32>, now: Instant) -> Ui<u32> {
    let mut ui = Ui::new(Theme::light());
    ui.set_size((300.0, 300.0), now);
    show(&mut ui, menu, now);
    ui
}

fn click(ui: &mut Ui<u32>, id: u32, now: Instant) -> Option<u32> {
    let area = ui.area(&id).unwrap();
    let at = (area.left + 5.0, area.top + 5.0);
    ui.mouse_down(at, now);
    ui.mouse_up(at, now)
}

#[test]
fn it_is_as_wide_as_what_is_chosen() {
    let now = Instant::now();
    let width = |chosen| {
        let area = shown(menu(chosen), now).area(&1).unwrap();
        assert_eq!(area.bottom - area.top, 36.0);
        area.right - area.left
    };
    assert!(width(1) > width(2));
}

#[test]
fn a_click_opens_it_and_the_next_one_closes_it() {
    let now = Instant::now();
    let mut ui = shown(menu(0), now);
    assert!(!ui.escape(now));
    assert_eq!(click(&mut ui, 1, now), None);
    assert!(ui.escape(now));
    assert!(!ui.escape(now));
    click(&mut ui, 1, now);
    // a click elsewhere only closes it
    assert_eq!(click(&mut ui, 2, now), None);
    assert!(!ui.escape(now));
    assert_eq!(click(&mut ui, 2, now), Some(2));
    assert_eq!(ui.new_row(), None);
}

#[test]
fn keys_choose() {
    let now = Instant::now();
    let mut ui = shown(menu(1), now);
    ui.focus_next(false);
    assert_eq!(ui.press_focused(now), None);
    ui.key(Key::Down);
    assert_eq!(ui.new_row(), None);
    assert_eq!(ui.press_focused(now), None);
    assert_eq!(ui.new_row(), Some((1, 2)));
    assert!(!ui.escape(now));
    // an arrow opens it, and only the next one goes on
    ui.key(Key::Down);
    ui.key(Key::End);
    ui.key(Key::Down);
    ui.press_focused(now);
    assert_eq!(ui.new_row(), Some((1, 3)));
    ui.key(Key::Up);
    ui.key(Key::Up);
    ui.press_focused(now);
    assert_eq!(ui.new_row(), Some((1, 0)));
}

#[test]
fn the_one_that_is_chosen_is_nothing_new() {
    let now = Instant::now();
    let mut ui = shown(menu(1), now);
    click(&mut ui, 1, now);
    ui.press_focused(now);
    assert_eq!(ui.new_row(), None);
    assert!(!ui.escape(now));
}

#[test]
fn it_closes_when_the_user_goes_away() {
    let now = Instant::now();
    let mut ui = shown(menu(1), now);
    ui.set_active(true);
    let ways: [fn(&mut Ui<u32>, Instant); 5] = [
        |ui, _| ui.focus_next(false),
        |ui, _| ui.set_active(false),
        |ui, now| ui.set_size((310.0, 300.0), now),
        |ui, now| show(ui, menu(1).enabled(false), now),
        |ui, now| ui.show(Button::new(2, "Lưu"), now),
    ];
    for (at, way) in ways.into_iter().enumerate() {
        ui.set_size((300.0, 300.0), now);
        show(&mut ui, menu(1), now);
        click(&mut ui, 1, now);
        way(&mut ui, now);
        assert!(!ui.escape(now), "{at}");
    }
}

#[test]
fn it_stays_open_when_something_else_changes() {
    let now = Instant::now();
    let mut ui = shown(menu(1), now);
    click(&mut ui, 1, now);
    ui.key(Key::Down);
    show(&mut ui, menu(1), now);
    ui.press_focused(now);
    assert_eq!(ui.new_row(), Some((1, 2)));
}

#[test]
fn an_empty_one_does_not_open() {
    let now = Instant::now();
    let mut ui = shown(Menu::new(1, "Ngôn ngữ", Some(3)), now);
    assert_eq!(click(&mut ui, 1, now), None);
    assert!(!ui.escape(now));
}

#[test]
fn letters_go_to_a_choice() {
    let now = Instant::now();
    let fruits = ["Cam", "Chanh", "Chuối", "Ổi", "Đào"];
    let new = || {
        let menu = Menu::new(1, "Quả", Some(0));
        let mut ui = shown(
            fruits.iter().fold(menu, |menu, text| menu.choice(*text)),
            now,
        );
        ui.focus_next(false);
        ui
    };
    let write = |ui: &mut Ui<u32>, text: &str, pause: u64| {
        let mut now = now;
        for letter in text.chars() {
            assert!(ui.letter(letter, now), "{letter}");
            now += Duration::from_millis(pause);
        }
        ui.press_focused(now);
        ui.new_row().map(|(_, row)| row)
    };
    // it opens too
    assert_eq!(write(&mut new(), "đ", 0), Some(4));
    assert_eq!(write(&mut new(), "chu", 100), Some(2));
    // after a while it is a new word
    assert_eq!(write(&mut new(), "chuđ", 2000), Some(4));
    // the same letter goes on, and around
    assert_eq!(write(&mut new(), "c", 100), Some(1));
    assert_eq!(write(&mut new(), "cc", 100), Some(2));
    assert_eq!(write(&mut new(), "ccc", 100), None);
    // nothing begins with it, so it stays
    assert_eq!(write(&mut new(), "đx", 100), Some(4));
    // the space bar has done its work already, and Enter is a letter for Windows too
    let mut ui = new();
    assert!(!ui.letter(' ', now) && !ui.letter('\r', now) && !ui.escape(now));
    ui.focus_next(false);
    assert!(!ui.letter('c', now));
}

/// Each choice has a number for screen readers. More of them would take the numbers of other controls.
#[test]
fn it_closes_when_there_are_other_choices() {
    let now = Instant::now();
    for other in [
        menu(0).choice("Français"),
        Menu::new(1, "Ngôn ngữ", None).choice("English"),
    ] {
        let mut ui = shown(menu(0), now);
        click(&mut ui, 1, now);
        show(&mut ui, other, now);
        assert!(!ui.escape(now));
    }
}
