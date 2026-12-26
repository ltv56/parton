//! A frame that draws only what is out of date looks like one that draws everything.

use std::time::{Duration, Instant};

use parton::{Frame, Surface, animations_enabled};
use parton_ui::{
    Button, Checkbox, Color, Field, Group, Key, Label, Picker, Progress, Shadow, Slider, Switch,
    Theme, Ui,
};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;
use windows::core::Result;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const SIZE: (f32, f32) = (320.0, 260.0);
const SAVE: u32 = 1;
const SWITCH: u32 = 2;
const CHECK: u32 = 3;
const SLIDER: u32 = 4;
const PAGE: u32 = 5;
const FIELD: u32 = 6;
const LIGHT: u32 = 10;
const DARK: u32 = 11;

/// Numbers that look random, and are the same in each run.
struct Dice(u32);

impl Dice {
    fn roll(&mut self, below: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 % below
    }
}

struct App {
    ui: Ui<u32>,
    on: bool,
    ticked: bool,
    chosen: u32,
    value: f64,
    saved: u32,
}

impl App {
    fn new(theme: Theme, now: Instant) -> Self {
        let mut app = Self {
            ui: Ui::new(theme),
            on: true,
            ticked: false,
            chosen: LIGHT,
            value: 0.4,
            saved: 0,
        };
        app.ui.set_size(SIZE, now);
        app.show(now);
        app
    }

    fn show(&mut self, now: Instant) {
        let look = Picker::new("Look", self.chosen)
            .choice(LIGHT, "Light")
            .choice(DARK, "A dark one");
        let slider = Slider::new(SLIDER, "Size", self.value).text(format!("{:.2}", self.value));
        let card = Group::column()
            .card()
            .with(
                Group::row()
                    .with(Label::new("Remind me").fill())
                    .with(Switch::new(SWITCH, "Remind me", self.on)),
            )
            .with(slider)
            .with(Checkbox::new(
                CHECK,
                "Kể cả khi đang mở ứng dụng khác",
                self.ticked,
            ))
            .with(Progress::new("Done", self.value as f32));
        let page = Group::column()
            .padding(16.0)
            .gap(12.0)
            .with(card)
            .with(look)
            .with(Field::new(FIELD, "Name").hint("Name"))
            .with(Group::row().card().with(Label::new("The last one")))
            .scroll(PAGE);
        let save = Button::new(SAVE, format!("Save {}", self.saved))
            .main()
            .tip("Keeps it for the next time");
        self.ui.show(
            Group::column()
                .gap(0.0)
                .with(Group::row().padding(12.0).with(save))
                .with(page),
            now,
        );
    }

    fn clicked(&mut self, id: Option<u32>, now: Instant) {
        match id {
            Some(SAVE) => self.saved += 1,
            Some(SWITCH) => self.on = !self.on,
            Some(CHECK) => self.ticked = !self.ticked,
            Some(LIGHT | DARK) => self.chosen = id.unwrap(),
            _ => return,
        }
        self.show(now);
    }

    fn something(&mut self, dice: &mut Dice, now: Instant) {
        let at = (dice.roll(330) as f32, dice.roll(270) as f32);
        let ui = &mut self.ui;
        let clicked = match dice.roll(16) {
            0..=2 => {
                ui.mouse_moved(Some(at), now);
                None
            }
            3 => {
                ui.mouse_moved(None, now);
                None
            }
            4..=6 => {
                ui.mouse_down(at, now);
                None
            }
            7 | 8 => ui.mouse_up(at, now),
            9 => {
                ui.mouse_wheel(at, [120, -120, 30, -50][dice.roll(4) as usize], now);
                None
            }
            10 | 11 => {
                ui.focus_next(dice.roll(3) == 0);
                None
            }
            12 => ui.press_focused(now),
            13 => ui.key([Key::Left, Key::Right, Key::Down, Key::PageUp][dice.roll(4) as usize]),
            14 => {
                ui.set_active(dice.roll(3) > 0);
                None
            }
            _ => None,
        };
        self.clicked(clicked, now);
        if let Some((_, value)) = self.ui.new_value() {
            self.value = value;
            self.show(now);
        }
    }
}

fn paint(app: &App, frame: &Frame, now: Instant) -> Result<()> {
    let window = app.ui.theme().window;
    let color = D2D1_COLOR_F {
        r: window.red,
        g: window.green,
        b: window.blue,
        a: 1.0,
    };
    let target: &ID2D1DCRenderTarget = frame.as_interface();
    unsafe { target.Clear(Some(&color)) };
    app.ui.draw(frame, now)
}

fn go_on(theme: Theme, scale: f32, seed: u32) {
    let (width, height) = ((SIZE.0 * scale) as u32, (SIZE.1 * scale) as u32);
    let surface = Surface::new(96.0 * scale).unwrap();
    let (whole, parts) = (Bitmap::new(width, height), Bitmap::new(width, height));
    let (mut dice, mut now) = (Dice(seed), Instant::now());
    let mut app = App::new(theme, now);
    let mut small = 0;
    for step in 0..200 {
        now += Duration::from_millis([4, 7, 16, 60, 700][dice.roll(5) as usize]);
        if dice.roll(3) == 0 {
            app.something(&mut dice, now);
        }
        app.ui.tick(now);
        if let Some(part) = app.ui.stale(scale) {
            let [left, top, right, bottom] = part;
            assert!(left >= 0 && top >= 0 && right <= width as i32 && bottom <= height as i32);
            small += u32::from((right - left) * (bottom - top) < (width * height / 3) as i32);
            let frame = |frame: &Frame| paint(&app, frame, now);
            surface.draw_part(parts.dc.0, part, frame).unwrap();
        }
        whole
            .draw(&surface, |frame| paint(&app, frame, now))
            .unwrap();
        let (whole, parts) = (whole.pixels(), parts.pixels());
        if let Some(at) = (0..whole.len()).find(|at| whole[*at] != parts[*at]) {
            let (x, y) = (at as u32 % width, at as u32 / width);
            let (whole, part) = (whole[at], parts[at]);
            panic!(
                "{whole:06x} and not {part:06x} at {x} {y}, step {step}, seed {seed}, scale {scale}"
            );
        }
    }
    assert!(small > 5 || !animations_enabled(), "{small} small frames");
}

#[test]
fn a_light_window_looks_the_same() {
    for seed in 1..=3 {
        go_on(Theme::light(), 1.0, seed * 7919);
    }
}

#[test]
fn a_dark_window_looks_the_same() {
    for seed in 5..=7 {
        go_on(Theme::dark(), 1.0, seed * 7919);
    }
}

#[test]
fn it_looks_the_same_on_other_screens() {
    for (seed, scale) in [(9, 1.25), (10, 1.5), (11, 1.75), (12, 2.0)] {
        go_on(Theme::light(), scale, seed * 7919);
    }
}

#[test]
fn only_what_changes_is_out_of_date() {
    let start = Instant::now();
    let mut app = App::new(Theme::light(), start);
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(320, 260));
    let later = |seconds| start + Duration::from_secs(seconds);
    let rest = |app: &App, now| {
        let frame = |frame: &Frame| paint(app, frame, now);
        surface.draw(bitmap.dc.0, 320, 260, frame).unwrap();
        assert_eq!(app.ui.stale(1.0), None);
    };
    let is_near = |app: &App, id| {
        let [left, top, right, bottom] = app.ui.stale(1.0).unwrap().map(|edge| edge as f32);
        let area = app.ui.area(&id).unwrap();
        assert!(left <= area.left - 4.0 && right >= area.right + 4.0);
        assert!(top <= area.top - 4.0 && bottom >= area.bottom + 4.0);
        assert!(left > area.left - 40.0 && right < area.right + 40.0);
        assert!(top > area.top - 40.0 && bottom < area.bottom + 40.0);
    };
    rest(&app, later(1));
    let area = app.ui.area(&SWITCH).unwrap();
    app.ui
        .mouse_moved(Some((area.left + 5.0, area.top + 5.0)), later(2));
    is_near(&app, SWITCH);
    rest(&app, later(3));
    app.ui.mouse_moved(Some((0.0, 0.0)), later(4));
    rest(&app, later(5));
    app.ui.focus_next(false);
    is_near(&app, SAVE);
    rest(&app, later(6));
    app.show(later(7));
    assert_eq!(app.ui.stale(1.0), None);
    app.on = false;
    app.show(later(7));
    is_near(&app, SWITCH);
    rest(&app, later(8));
    // the button gets wider, so others may move
    app.saved = 1_000_000;
    app.show(later(9));
    assert_eq!(app.ui.stale(1.0), Some([0, 0, 320, 260]));
}

#[test]
fn a_part_that_misses_something_leaves_it_for_the_next_frame() {
    let now = Instant::now();
    let app = App::new(Theme::light(), now);
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(320, 260));
    let draw = |part| {
        let frame = |frame: &Frame| paint(&app, frame, now);
        surface.draw_part(bitmap.dc.0, part, frame).unwrap();
        app.ui.stale(1.0)
    };
    let all = [0, 0, 320, 260];
    assert_eq!(app.ui.stale(1.0), Some(all));
    assert_eq!(app.ui.stale(1.5), Some([0, 0, 480, 390]));
    assert_eq!(draw([0, 0, 320, 100]), Some(all));
    assert_eq!(draw(all), None);
    assert!(!app.ui.needs_frame());
}

/// Shows one and then the other, with the mouse button down near the right edge.
fn changes(before: impl Fn() -> Group<u32>, after: impl Fn() -> Group<u32>) {
    let start = Instant::now();
    let later = |seconds| start + Duration::from_secs(seconds);
    let (surface, parts, whole) = (
        Surface::new(96.0).unwrap(),
        Bitmap::new(320, 260),
        Bitmap::new(320, 260),
    );
    // softer than ours, so it goes further out
    let shadow = Shadow {
        color: Color::rgb(0xFFFFFF),
        down: 4.0,
        blur: 20.0,
    };
    let theme = Theme {
        pill_shadows: vec![shadow],
        ..Theme::dark()
    };
    let mut app = App::new(theme, start);
    app.ui.show(before(), later(1));
    app.ui.mouse_down((248.0, 76.0), later(1));
    let draw = |app: &App, now| {
        let frame = |frame: &Frame| paint(app, frame, now);
        if let Some(part) = app.ui.stale(1.0) {
            surface.draw_part(parts.dc.0, part, frame).unwrap();
        }
        surface.draw(whole.dc.0, 320, 260, frame).unwrap();
        assert!(parts.pixels() == whole.pixels());
    };
    draw(&app, later(1));
    draw(&app, later(2));
    app.ui.show(after(), later(3));
    draw(&app, later(3));
}

#[test]
fn nothing_of_a_long_value_stays() {
    let slider = |text: &'static str| {
        move || {
            let slider = Slider::new(SLIDER, "Size", 1.0).text(text);
            Group::column().padding(60.0).with(slider)
        }
    };
    changes(slider("one hundred and fifty"), slider("2"));
}

#[test]
fn a_choice_can_be_there_at_once() {
    // nothing is chosen at first
    let picker = |chosen| {
        move || {
            let picker = Picker::new("Look", chosen).choice(LIGHT, "Light");
            let picker = picker.choice(DARK, "Dark");
            Group::row().padding(120.0).with(picker)
        }
    };
    changes(picker(0), picker(DARK));
}

#[test]
fn a_card_can_come_without_moving_anything() {
    let column = || Group::column().padding(20.0).with(Label::new("Tên"));
    changes(column, move || column().card());
}
