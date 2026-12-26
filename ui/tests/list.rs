//! A long list, of which only a few rows are there.

use std::cell::Cell;
use std::time::{Duration, Instant};

use parton_ui::{Button, Group, Label, Theme, Ui};

const LIST: usize = usize::MAX;
const SECOND: Duration = Duration::from_secs(1);

struct App {
    ui: Ui<usize>,
    count: usize,
    /// How many rows it was asked for.
    asked: Cell<usize>,
}

impl App {
    /// In a window of 300 x 300, with rows of 40.
    fn new(count: usize, now: Instant) -> Self {
        let mut app = Self {
            ui: Ui::new(Theme::light()),
            count,
            asked: Cell::new(0),
        };
        app.ui.set_size((300.0, 300.0), now);
        app.show(now);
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
        let content = Group::column().gap(0.0).with(Label::new("Trên"));
        self.ui.show(content.with(list), now);
    }

    /// As the loop of an app does it.
    fn go_on(&mut self, now: Instant) {
        self.ui.tick(now);
        if self.ui.wants_rows() {
            self.show(now);
        }
        assert!(!self.ui.wants_rows());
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
    app.ui.key(parton_ui::Key::End);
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
