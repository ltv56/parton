//! Parts that leave something behind on their way, like a drop of water.

use std::time::{Duration, Instant};

use parton::{Frame, Surface, animations_enabled};
use parton_ui::{Color, Group, Picker, Slider, Switch, Theme, Ui};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const SIZE: (u32, u32) = (300, 90);
const PILL: u32 = 0xFF0000;

fn show(ui: &mut Ui<u32>, chosen: u32, now: Instant) {
    let picker = Picker::new("Cỡ", chosen);
    let picker = picker.choice(1, "Nhỏ").choice(2, "Vừa").choice(3, "Lớn");
    ui.show(Group::column().padding(10.0).with(picker), now);
}

fn shown(flowing: bool, now: Instant) -> Ui<u32> {
    let mut ui = Ui::new(Theme {
        flowing,
        fill: Color::rgb(0),
        quiet: Color::rgb(0),
        on_window: Color::rgb(0),
        pill: Color::rgb(PILL),
        on_pill: Color::rgb(PILL),
        pill_shadows: Vec::new(),
        ..Theme::light()
    });
    ui.set_size((SIZE.0 as f32, SIZE.1 as f32), now);
    show(&mut ui, 1, now);
    ui
}

fn picture(ui: &Ui<u32>, now: Instant) -> Bitmap {
    let bitmap = Bitmap::new(SIZE.0, SIZE.1);
    let surface = Surface::new(96.0).unwrap();
    let draw = |frame: &Frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        unsafe { target.Clear(Some(&Default::default())) };
        ui.draw(frame, now)
    };
    bitmap.draw(&surface, draw).unwrap();
    bitmap
}

fn pixels(ui: &Ui<u32>, now: Instant) -> Vec<Vec<u32>> {
    let bitmap = picture(ui, now);
    let all = bitmap.pixels();
    all.chunks(SIZE.0 as usize).map(<[u32]>::to_vec).collect()
}

/// The first and the last column with the colour of the pill.
fn sides(pixels: &[Vec<u32>]) -> (usize, usize) {
    let columns = 0..SIZE.0 as usize;
    let mut lit = columns.filter(|&x| pixels.iter().any(|row| row[x] == PILL));
    let first = lit.next().unwrap();
    (first, lit.next_back().unwrap())
}

#[test]
fn the_pill_leaves_a_drop_behind() {
    if !animations_enabled() {
        return;
    }
    let start = Instant::now();
    let on_the_way = start + Duration::from_millis(70);
    for (from, to) in [(1, 3), (3, 1)] {
        let [plain, flowing] = [false, true].map(|flowing| {
            let mut ui = shown(flowing, start - Duration::from_secs(9));
            show(&mut ui, from, start - Duration::from_secs(5));
            show(&mut ui, to, start);
            sides(&pixels(&ui, on_the_way))
        });
        let width = |(left, right)| right - left;
        assert!(width(flowing) > width(plain) + 10, "{plain:?} {flowing:?}");
        // it is in front of the drop
        let front = |(left, right)| if to == 3 { right } else { left };
        assert_eq!(front(flowing), front(plain));
    }
}

#[test]
fn the_knob_of_a_switch_does_it_too() {
    if !animations_enabled() {
        return;
    }
    let start = Instant::now();
    let on_the_way = start + Duration::from_millis(70);
    for to in [true, false] {
        let [plain, flowing] = [false, true].map(|flowing| {
            let mut ui = Ui::new(Theme {
                flowing,
                track: Color::rgb(0),
                accent: Color::rgb(0),
                knob: Color::rgb(PILL),
                on_accent: Color::rgb(PILL),
                knob_shadows: Vec::new(),
                ..Theme::light()
            });
            ui.set_size((SIZE.0 as f32, SIZE.1 as f32), start);
            ui.show(Switch::new(1, "Tối", !to), start);
            ui.show(Switch::new(1, "Tối", to), start);
            let end = pixels(&ui, start + Duration::from_secs(5));
            (sides(&pixels(&ui, on_the_way)), end)
        });
        let width = |(left, right)| right - left;
        assert!(width(flowing.0) > width(plain.0) + 3, "{plain:?}");
        assert!(plain.1 == flowing.1);
    }
}

/// The value comes out of the knob and stays with it.
#[test]
fn the_value_of_a_slider_hangs_on_the_knob() {
    let start = Instant::now();
    let later = |seconds| start + Duration::from_secs(seconds);
    let [plain, flowing] = [false, true].map(|flowing| {
        let mut ui = Ui::new(Theme {
            flowing,
            accent: Color::rgb(PILL),
            ..Theme::dark()
        });
        ui.set_size((SIZE.0 as f32, 90.0), start);
        let slider = Slider::new(1, "Cỡ", 0.5).text("50%");
        ui.show(
            Group::column()
                .padding(20.0)
                .with(Group::column().padding(20.0).with(slider)),
            start,
        );
        let rest = pixels(&ui, start);
        let area = ui.area(&1).unwrap();
        let middle = (
            (area.left + area.right) / 2.0,
            (area.top + area.bottom) / 2.0,
        );
        assert!(ui.mouse_down(middle, start));
        let held = pixels(&ui, later(5));
        ui.mouse_up(middle, later(5));
        let after = pixels(&ui, later(10));
        assert!(rest == after);
        assert!(!ui.needs_frame());
        // straight up from the top of the knob, to the edge of the value
        let up = middle.1 as usize - 22..middle.1 as usize - 14;
        up.map(|y| held[y][middle.0 as usize]).collect::<Vec<_>>()
    });
    assert!(plain.iter().any(|&pixel| pixel != PILL), "{plain:X?}");
    assert!(flowing.iter().all(|&pixel| pixel == PILL), "{flowing:X?}");
}

#[test]
fn it_ends_as_if_nothing_flowed() {
    let start = Instant::now();
    let end = start + Duration::from_secs(5);
    let [plain, flowing] = [false, true].map(|flowing| {
        let mut ui = shown(flowing, start);
        pixels(&ui, start);
        show(&mut ui, 3, start);
        let end = pixels(&ui, end);
        assert!(!ui.needs_frame());
        end
    });
    assert!(plain == flowing);
}

/// The drop is slower, so it needs frames for longer.
#[test]
fn it_is_drawn_until_the_drop_is_there() {
    if !animations_enabled() {
        return;
    }
    let start = Instant::now();
    let last = |flowing| {
        let mut ui = shown(flowing, start);
        show(&mut ui, 3, start);
        let mut frames = (0..60).map(|frame| start + Duration::from_millis(frame * 40));
        frames.position(|now| {
            picture(&ui, now);
            !ui.needs_frame()
        })
    };
    assert!(last(true).unwrap() > last(false).unwrap());
}
