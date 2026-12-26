//! Pictures on buttons.

use std::time::{Duration, Instant};

use parton::{Frame, Surface};
use parton_ui::{Button, Color, Group, Icon, Theme, Ui};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const INK: u32 = 0x00FF00;

fn shown(button: Button<u32>, now: Instant) -> Ui<u32> {
    let mut ui = Ui::new(Theme {
        fill: Color::rgb(0),
        on_fill: Color::rgb(INK),
        ..Theme::dark()
    });
    ui.set_size((300.0, 100.0), now);
    ui.show(Group::row().with(button), now);
    ui
}

/// The first and the last column, and the same for the rows, where something is written on the button.
fn ink(ui: &Ui<u32>, now: Instant) -> [u32; 4] {
    let bitmap = Bitmap::new(300, 100);
    let surface = Surface::new(96.0).unwrap();
    let draw = |frame: &Frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        unsafe { target.Clear(Some(&Default::default())) };
        ui.draw(frame, now)
    };
    bitmap.draw(&surface, draw).unwrap();
    let dark = |x: &u32, y: &u32| bitmap.pixel(*x, *y) & 0xFF00 < 0x4000;
    let columns: Vec<_> = (0..300).filter(|x| !(0..36).all(|y| dark(x, &y))).collect();
    let rows: Vec<_> = (0..36).filter(|y| !(0..300).all(|x| dark(&x, y))).collect();
    [
        columns[0],
        *columns.last().unwrap(),
        rows[0],
        *rows.last().unwrap(),
    ]
}

#[test]
fn it_is_before_the_text() {
    let now = Instant::now();
    let without = shown(Button::new(1, "Xóa"), now);
    let with = shown(Button::new(1, "Xóa").icon(Icon::DELETE), now);
    let width = |ui: &Ui<u32>| ui.area(&1).unwrap().right;
    assert_eq!(width(&with), width(&without) + 24.0);
    let ([_, text_end, ..], [icon, end, ..]) = (ink(&without, now), ink(&with, now));
    assert_eq!(end, text_end + 24);
    assert!((15..19).contains(&icon), "{icon}");
}

#[test]
fn alone_it_is_in_the_middle_of_a_square() {
    let now = Instant::now();
    for icon in [Icon::CLOSE, Icon::ADD, Icon::new('\u{E713}')] {
        let mut ui = shown(Button::only_icon(1, icon, "Đóng"), now);
        let area = ui.area(&1).unwrap();
        assert_eq!((area.right, area.bottom), (36.0, 36.0));
        let [left, right, top, bottom] = ink(&ui, now);
        assert!(
            right - left >= 8 && right - left < 18,
            "{icon:?} {left} {right}"
        );
        assert!((left + right).abs_diff(35) <= 1, "{icon:?} {left} {right}");
        assert!((top + bottom).abs_diff(35) <= 2, "{icon:?} {top} {bottom}");
        // what it means shows up as a tip
        ui.mouse_moved(Some((10.0, 10.0)), now);
        ui.mouse_moved(Some((11.0, 10.0)), now);
        assert_eq!(ui.tick(now), Some(Duration::from_millis(500)));
    }
}

#[test]
fn another_icon_is_drawn() {
    let now = Instant::now();
    let mut ui = shown(Button::only_icon(1, Icon::ADD, "Nút"), now);
    let add = ink(&ui, now);
    ui.show(
        Group::row().with(Button::only_icon(1, Icon::MORE, "Nút")),
        now,
    );
    assert!(ui.needs_frame());
    assert_ne!(ink(&ui, now), add);
}
