//! A long list, of which only a few rows are there.

use std::cell::Cell;
use std::time::{Duration, Instant};

use parton::{Frame, Surface};
use parton_ui::{Area, Button, Color, Group, Key, Label, Theme, Ui};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const LIST: usize = usize::MAX;
const SECOND: Duration = Duration::from_secs(1);

struct App {
    ui: Ui<usize>,
    count: usize,
    /// None when the user can't choose a row.
    chosen: Option<Option<usize>>,
    /// How many rows it was asked for.
    asked: Cell<usize>,
}

impl App {
    /// In a window of 300 x 300, with rows of 40.
    fn new(count: usize, now: Instant) -> Self {
        let mut app = Self {
            ui: Ui::new(Theme::light()),
            count,
            chosen: None,
            asked: Cell::new(0),
        };
        app.ui.set_size((300.0, 300.0), now);
        app.show(now);
        app
    }

    /// The same, and the user can choose a row.
    fn choosing(count: usize, chosen: Option<usize>, now: Instant) -> Self {
        let mut app = Self::new(count, now);
        app.chosen = Some(chosen);
        app.show(now);
        app.go_on(now);
        app
    }

    fn show(&mut self, now: Instant) {
        self.asked.set(0);
        let list = self.ui.list(LIST, self.count, 40.0, |at| {
            self.asked.set(self.asked.get() + 1);
            Group::row()
                .with(Button::new(at, "Nút"))
                .with(Label::new(at.to_string()))
        });
        let list = match self.chosen {
            Some(chosen) => list.chosen("Việc", chosen),
            None => list,
        };
        let content = Group::column().gap(0.0).with(Label::new("Trên"));
        self.ui.show(content.with(list), now);
    }

    /// As the loop of an app does it.
    fn go_on(&mut self, now: Instant) {
        if let Some((list, row)) = self.ui.new_row() {
            assert_eq!(list, LIST);
            self.chosen = Some(Some(row));
            self.show(now);
        }
        self.ui.tick(now);
        if self.ui.wants_rows() {
            self.show(now);
        }
        assert!(!self.ui.wants_rows());
    }

    /// Presses a key, and waits until nothing scrolls. Returns the chosen row.
    fn key(&mut self, key: Key, now: &mut Instant) -> Option<usize> {
        assert_eq!(self.ui.key(key), None);
        self.rest(now);
        self.chosen.unwrap()
    }

    fn rest(&mut self, now: &mut Instant) {
        for _ in 0..30 {
            self.go_on(*now);
            *now += Duration::from_millis(16);
        }
    }

    /// The colour in the row, near its right edge where nothing else is.
    fn colors(&self, rows: &[usize], now: Instant) -> Vec<u32> {
        let bitmap = Bitmap::new(300, 300);
        let surface = Surface::new(96.0).unwrap();
        let draw = |frame: &Frame| {
            let target: &ID2D1DCRenderTarget = frame.as_interface();
            unsafe { target.Clear(Some(&Default::default())) };
            self.ui.draw(frame, now)
        };
        bitmap.draw(&surface, draw).unwrap();
        let color = |row: &usize| bitmap.pixel(250, self.top(*row) as u32 + 18);
        rows.iter().map(color).collect()
    }

    fn top(&self, row: usize) -> f32 {
        self.ui.area(&row).unwrap().top
    }
}

#[test]
fn it_asks_only_for_rows_that_can_be_seen() {
    let now = Instant::now();
    for count in [0, 1, 5, 20, 100_000] {
        let app = App::new(count, now);
        let asked = app.asked.get();
        assert!(asked <= 12 && asked >= count.min(7), "{asked} of {count}");
        assert!(!app.ui.wants_rows());
    }
}

#[test]
fn rows_are_where_they_belong() {
    let start = Instant::now();
    let mut app = App::new(100_000, start);
    let first = app.top(0);
    assert_eq!(app.top(1), first + 40.0);
    let mut now = start;
    for notch in 1..=30 {
        app.ui.mouse_wheel((100.0, 200.0), -120, now);
        // also while it moves
        for _ in 0..5 {
            now += Duration::from_millis(16);
            app.go_on(now);
        }
        now += SECOND;
        app.go_on(now);
        let up = notch as f32 * 96.0;
        let row = (up / 40.0) as usize + 1;
        assert_eq!(app.top(row), first + row as f32 * 40.0 - up);
        // at the bottom there is one too
        assert!(app.ui.area(&(row + 5)).is_some());
    }
}

#[test]
fn the_end_is_the_last_row() {
    let start = Instant::now();
    let mut app = App::new(100_000, start);
    app.ui.key(Key::End);
    app.go_on(start + SECOND);
    app.go_on(start + 10 * SECOND);
    let last = app.ui.area(&99_999).unwrap();
    assert!((last.bottom + 2.0 - 300.0).abs() < 1.0, "{last:?}");
    assert!(app.asked.get() <= 12);

    // most of them go away
    app.count = 9;
    app.show(start + 11 * SECOND);
    app.go_on(start + 11 * SECOND);
    let last = app.ui.area(&8).unwrap();
    assert!((last.bottom + 2.0 - 300.0).abs() < 1.0, "{last:?}");
}

#[test]
fn a_higher_window_wants_more_rows() {
    let now = Instant::now();
    let mut app = App::new(1000, now);
    assert!(app.ui.area(&20).is_none());
    app.ui.set_size((300.0, 1000.0), now);
    assert!(app.ui.wants_rows());
    app.go_on(now);
    assert_eq!(app.top(20), app.top(0) + 800.0);
}

/// In the row, where nothing else is.
fn beside(app: &App, row: usize) -> (f32, f32) {
    (250.0, app.top(row) + 18.0)
}

#[test]
fn a_click_chooses_a_row() {
    let now = Instant::now();
    let mut app = App::choosing(100, None, now);
    let at = beside(&app, 3);
    assert!(app.ui.mouse_down(at, now));
    assert_eq!(app.ui.new_row(), Some((LIST, 3)));
    assert_eq!(app.ui.new_row(), None);
    // the app hears of it as a new row, not as a click
    assert_eq!(app.ui.mouse_up(at, now), None);

    // a button in a row is still a button
    let button = app.ui.area(&4).unwrap();
    let at = (button.left + 5.0, button.top + 5.0);
    app.ui.mouse_down(at, now);
    assert_eq!(app.ui.mouse_up(at, now), Some(4));
    assert_eq!(app.ui.new_row(), None);
}

#[test]
fn a_click_finds_the_row_after_scrolling() {
    let mut now = Instant::now();
    let mut app = App::choosing(100_000, Some(50_000), now);
    app.ui.focus_next(false);
    app.rest(&mut now);
    app.ui.mouse_down(beside(&app, 49_998), now);
    assert_eq!(app.ui.new_row(), Some((LIST, 49_998)));
}

#[test]
fn a_click_below_the_last_row_does_nothing() {
    let now = Instant::now();
    let mut app = App::choosing(2, None, now);
    assert!(!app.ui.mouse_down((250.0, 280.0), now));
    assert_eq!(app.ui.new_row(), None);
}

#[test]
fn keys_choose_a_row_that_is_not_there_yet() {
    let mut now = Instant::now();
    let mut app = App::choosing(100_000, None, now);
    app.ui.focus_next(false);
    assert_eq!(app.key(Key::Down, &mut now), Some(0));
    assert_eq!(app.key(Key::Down, &mut now), Some(1));
    assert_eq!(app.key(Key::End, &mut now), Some(99_999));
    let last = app.ui.area(&99_999).unwrap();
    assert!(last.bottom < 300.0, "{last:?}");
    assert_eq!(app.key(Key::Up, &mut now), Some(99_998));
    let page = 99_998 - app.key(Key::PageUp, &mut now).unwrap();
    assert!((4..7).contains(&page), "{page}");
    assert_eq!(app.key(Key::Home, &mut now), Some(0));
    assert!(app.top(0) > 0.0);
}

#[test]
fn fast_keys_are_not_lost() {
    let mut now = Instant::now();
    let mut app = App::choosing(100, Some(10), now);
    app.ui.focus_next(false);
    app.rest(&mut now);
    for _ in 0..5 {
        app.ui.key(Key::Down);
    }
    assert_eq!(app.ui.new_row(), Some((LIST, 15)));
}

#[test]
fn tab_goes_into_the_chosen_row_only() {
    let mut now = Instant::now();
    let mut app = App::choosing(100, Some(2), now);
    // the list, the button in its row, and around
    for press in [None, Some(2), None, Some(2)] {
        app.ui.focus_next(false);
        app.rest(&mut now);
        let pressed = app.ui.press_focused(now);
        assert_eq!(pressed, Some(press.unwrap_or(LIST)));
    }
    // from the button on to the next row
    assert_eq!(app.key(Key::Down, &mut now), Some(3));
    assert_eq!(app.ui.press_focused(now), Some(LIST));
}

#[test]
fn the_keyboard_stays_in_the_list_when_its_row_goes_away() {
    let mut now = Instant::now();
    let mut app = App::choosing(1000, Some(0), now);
    app.ui.focus_next(false);
    app.ui.focus_next(false);
    app.rest(&mut now);
    for _ in 0..20 {
        app.ui.mouse_wheel((100.0, 200.0), -120, now);
        app.rest(&mut now);
    }
    assert!(app.ui.area(&0).is_none());
    assert_eq!(app.key(Key::Down, &mut now), Some(1));
    // and it is back where that row is
    assert!(app.top(1) > 0.0);
}

#[test]
fn the_chosen_row_and_the_one_under_the_mouse_have_a_colour() {
    let now = Instant::now();
    let mut app = App::choosing(100, Some(1), now);
    let theme = Theme {
        row_chosen: Color::rgb(0x00FF00),
        row_hover: Color::rgb(0x0000FF),
        ..Theme::light()
    };
    app.ui.set_theme(theme, now);
    assert_eq!(app.colors(&[0, 1, 2], now), [0, 0x00FF00, 0]);
    app.ui.mouse_moved(Some(beside(&app, 2)), now);
    assert_eq!(app.colors(&[0, 1, 2], now), [0, 0x00FF00, 0x0000FF]);
    // also over the button in the row
    let button = app.ui.area(&0).unwrap();
    app.ui
        .mouse_moved(Some((button.left + 5.0, button.top + 5.0)), now);
    assert_eq!(app.colors(&[0, 1, 2], now), [0x0000FF, 0x00FF00, 0]);
    app.ui.mouse_moved(None, now);
    assert_eq!(app.colors(&[0, 1, 2], now), [0, 0x00FF00, 0]);
}

#[test]
fn only_the_rows_that_change_are_drawn_again() {
    let now = Instant::now();
    let mut app = App::choosing(100, Some(1), now);
    app.colors(&[], now);
    assert_eq!(app.ui.stale(1.0), None);
    let rows = |app: &App, from: usize, to: usize| {
        let (top, bottom) = (app.top(from) - 2.0, app.top(to) + 38.0);
        let [_, first, _, last] = app.ui.stale(1.0).unwrap();
        assert!(first as f32 >= top - 2.0, "{first} {top}");
        assert!(last as f32 <= bottom + 2.0, "{last} {bottom}");
    };
    app.ui.mouse_moved(Some(beside(&app, 4)), now);
    rows(&app, 4, 4);
    app.colors(&[], now);
    app.chosen = Some(Some(2));
    app.show(now);
    rows(&app, 1, 2);
}

#[test]
fn a_row_that_can_not_be_there_is_not_chosen() {
    let now = Instant::now();
    let mut app = App::choosing(3, Some(7), now);
    app.ui.focus_next(false);
    app.ui.key(Key::Down);
    assert_eq!(app.ui.new_row(), Some((LIST, 0)));
    let Area { top, bottom, .. } = app.ui.area(&LIST).unwrap();
    assert_eq!(bottom - top, 120.0);
}

#[test]
fn rows_end_next_to_the_bar() {
    let now = Instant::now();
    let mut ui = Ui::new(Theme::light());
    ui.set_size((300.0, 300.0), now);
    let row = |at: usize| {
        Group::row()
            .fill()
            .with(Label::new("Việc").fill())
            .with(Button::new(at, "Nút"))
    };
    let list = ui.list(LIST, 100, 40.0, row).chosen("Việc", None);
    ui.show(Group::column().padding(30.0).with(list), now);
    let (list, button) = (ui.area(&LIST).unwrap(), ui.area(&0).unwrap());
    assert_eq!((list.left, list.right), (30.0, button.right));
    assert_eq!(list.right, 270.0 - 12.0);
}

#[test]
fn what_is_higher_than_its_row_still_belongs_to_it() {
    let now = Instant::now();
    let mut ui = Ui::new(Theme::light());
    ui.set_size((300.0, 300.0), now);
    let row = |at: usize| {
        Group::column()
            .with(Button::new(2 * at, "Nút"))
            .with(Button::new(2 * at + 1, "Nút"))
    };
    let list = ui.list(LIST, 100, 40.0, row).chosen("Việc", Some(1));
    ui.show(list, now);
    let mut stops = Vec::new();
    for _ in 0..4 {
        ui.focus_next(false);
        stops.extend(ui.press_focused(now));
    }
    assert_eq!(stops, [LIST, 2, 3, LIST]);
}

#[test]
fn a_row_that_went_away_is_not_chosen() {
    let now = Instant::now();
    let mut app = App::choosing(100, Some(3), now);
    app.ui.focus_next(false);
    app.ui.key(Key::End);
    app.count = 99;
    app.show(now);
    assert_eq!(app.ui.new_row(), None);
    app.ui.key(Key::End);
    app.show(now);
    assert_eq!(app.ui.new_row(), Some((LIST, 98)));
}

#[test]
fn a_button_in_a_row_has_its_tip() {
    let now = Instant::now();
    let mut ui = Ui::new(Theme::light());
    ui.set_size((300.0, 300.0), now);
    let row = |at: usize| Group::row().with(Button::new(at, "Xóa").tip("Xóa việc này"));
    let list = ui.list(LIST, 100, 40.0, row).chosen("Việc", None);
    ui.show(list, now);
    ui.mouse_moved(Some((10.0, 60.0)), now);
    ui.mouse_moved(Some((11.0, 60.0)), now);
    assert!(ui.tick(now).is_some());
}

#[test]
fn the_focus_is_seen_when_no_row_is_chosen() {
    let now = Instant::now();
    let mut app = App::choosing(100, None, now);
    let theme = Theme {
        focus: Color::rgb(0x00FF00),
        ..Theme::light()
    };
    app.ui.set_theme(theme, now);
    app.ui.set_active(true);
    let bitmap = Bitmap::new(300, 300);
    let surface = Surface::new(96.0).unwrap();
    let green = |app: &App| {
        let draw = |frame: &Frame| {
            let target: &ID2D1DCRenderTarget = frame.as_interface();
            unsafe { target.Clear(Some(&Default::default())) };
            app.ui.draw(frame, now)
        };
        bitmap.draw(&surface, draw).unwrap();
        let green: Vec<_> = (0..300)
            .filter(|y| bitmap.pixel(140, *y) == 0x00FF00)
            .collect();
        green
    };
    assert_eq!(green(&app), []);
    app.ui.focus_next(false);
    let line = green(&app);
    let (first, last) = (line[0] as f32, *line.last().unwrap() as f32);
    assert!(
        first >= app.ui.area(&LIST).unwrap().top && last > 280.0,
        "{line:?}"
    );
    // and all of it goes away with the first chosen row
    app.chosen = Some(Some(0));
    app.show(now);
    let [_, top, _, bottom] = app.ui.stale(1.0).unwrap();
    assert!(
        top as f32 <= first && bottom as f32 >= last,
        "{top} {bottom}"
    );
}

#[test]
fn tab_goes_past_an_empty_list() {
    let now = Instant::now();
    let mut ui = Ui::new(Theme::light());
    ui.set_size((300.0, 300.0), now);
    let list = ui.list(LIST, 0, 40.0, |at| Button::new(at, "Nút"));
    let column = Group::column().with(Button::new(7, "Thêm"));
    ui.show(column.with(list.chosen("Việc", None)), now);
    for _ in 0..2 {
        ui.focus_next(false);
        assert_eq!(ui.press_focused(now), Some(7));
    }
}
