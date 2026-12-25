//! Cards and their shadows.

use std::time::Instant;

use parton::{Frame, Surface};
use parton_ui::{Button, Color, Group, Label, Shadow, Theme, Ui};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

const WHITE: u32 = 0xFFFFFF;

/// A window of 300 by 200 at `scale`, white behind the controls.
fn picture(ui: &Ui<u32>, scale: f32) -> Bitmap {
    let bitmap = Bitmap::new((300.0 * scale) as u32, (200.0 * scale) as u32);
    let surface = Surface::new(96.0 * scale).unwrap();
    let draw = |frame: &Frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        let white = D2D1_COLOR_F {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        unsafe { target.Clear(Some(&white)) };
        ui.draw(frame, Instant::now())
    };
    bitmap.draw(&surface, draw).unwrap();
    bitmap
}

fn shown(content: Group<u32>, theme: Theme) -> Ui<u32> {
    let mut ui = Ui::new(theme);
    ui.set_size((300.0, 200.0), Instant::now());
    ui.show(content, Instant::now());
    ui
}

/// A card from 40, 40 to 260, 108.
fn on_a_card() -> Group<u32> {
    let card = Group::column().card().with(Button::new(1, "Đổi"));
    Group::column().padding(40.0).with(card)
}

fn theme(shadows: Vec<Shadow>) -> Theme {
    Theme {
        card: Color::rgb(0x00FF00),
        card_shine: Color::NONE,
        card_shadows: shadows,
        ..Theme::dark()
    }
}

#[test]
fn a_card_has_round_corners_and_room_inside() {
    let ui = shown(on_a_card(), theme(Vec::new()));
    let button = ui.area(&1).unwrap();
    assert_eq!((button.left, button.top), (56.0, 56.0));
    let bitmap = picture(&ui, 1.0);
    for (x, y, color) in [
        (40, 74, 0x00FF00),
        (39, 74, WHITE),
        (259, 74, 0x00FF00),
        (260, 74, WHITE),
        (150, 40, 0x00FF00),
        (150, 39, WHITE),
        (150, 107, 0x00FF00),
        (150, 108, WHITE),
        (41, 41, WHITE),
    ] {
        assert_eq!(bitmap.pixel(x, y), color, "{x} {y}");
    }
}

#[test]
fn a_shadow_is_soft_and_without_seams() {
    let shadow = Shadow {
        color: Color::rgb(0).with_alpha(0.5),
        down: 10.0,
        blur: 16.0,
    };
    let ui = shown(on_a_card(), theme(vec![shadow]));
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let bitmap = picture(&ui, scale);
        let at = |x: f32, y: f32| bitmap.pixel((x * scale) as u32, (y * scale) as u32) & 0xFF;
        // At its own edge, 10 below the card, a shadow is half as strong: a quarter black.
        assert!(at(150.0, 118.0).abs_diff(191) <= 6, "{}", at(150.0, 118.0));
        let down: Vec<_> = (109..150).map(|y| at(150.0, y as f32)).collect();
        assert!(down.is_sorted(), "{down:?}");
        assert_eq!(down.last(), Some(&0xFF));
        // left and right alike
        let (x, y) = ((35.0 * scale) as u32, (90.0 * scale) as u32);
        let right = bitmap.pixel(bitmap.width() - 1 - x, y);
        assert_eq!(bitmap.pixel(x, y), right, "{scale}");
        assert!(at(35.0, 90.0) < 0xF0);
        // it is lower than the card, so there is hardly any above
        assert!(at(150.0, 36.0) > 0xF0);
        // the same everywhere between the corners
        let row = |x: f32| at(x, 112.0);
        assert!((75..225).all(|x| row(x as f32) == row(150.0)), "{scale}");
        assert_eq!(
            bitmap.pixel((150.0 * scale) as u32, (98.0 * scale) as u32),
            0x00FF00
        );
    }
}

#[test]
fn only_the_main_button_has_a_shadow() {
    let shadow = Shadow {
        color: Color::rgb(0xFF0000).with_alpha(0.5),
        down: 4.0,
        blur: 8.0,
    };
    let glow = Theme {
        main_shadows: vec![shadow],
        ..theme(Vec::new())
    };
    let row = Group::row().padding(40.0).gap(60.0);
    let row = row
        .with(Button::new(1, "Lưu").main())
        .with(Button::new(2, "Đóng"));
    let ui = shown(row, glow);
    let bitmap = picture(&ui, 1.0);
    let below = |id| {
        let area = ui.area(&id).unwrap();
        bitmap.pixel(((area.left + area.right) / 2.0) as u32, area.bottom as u32)
    };
    let [_, red, green, blue] = below(1).to_be_bytes();
    assert!(
        red == 0xFF && green < 0xB0 && green == blue,
        "{:X}",
        below(1)
    );
    assert_eq!(below(2), WHITE);
}

#[test]
fn strange_values_in_a_theme_do_no_harm() {
    for value in [f32::NAN, f32::INFINITY, -5.0, 1e30] {
        let shadow = Shadow {
            color: Color::rgb(0).with_alpha(0.5),
            down: 0.0,
            blur: value,
        };
        let strange = Theme {
            card_radius: value,
            ..theme(vec![shadow])
        };
        let bitmap = picture(&shown(on_a_card(), strange), 1.0);
        // Direct2D leaves out a shape that has no numbers.
        if !value.is_nan() {
            assert_eq!(bitmap.pixel(150, 74), 0x00FF00, "{value}");
        }
    }
}

#[test]
fn light_falls_on_a_dark_card() {
    let shine = Theme {
        card_shine: Color::rgb(0xFF0000),
        ..theme(Vec::new())
    };
    let bitmap = picture(&shown(on_a_card(), shine), 1.0);
    let column = [39, 40, 41, 107, 108].map(|y| bitmap.pixel(150, y));
    assert_eq!(column, [WHITE, 0xFF0000, 0x00FF00, 0x00FF00, WHITE]);
}

#[test]
fn a_card_has_the_border_that_buttons_have() {
    let border = Theme {
        border: Color::rgb(0x0000FF),
        ..theme(Vec::new())
    };
    let bitmap = picture(&shown(on_a_card(), border), 1.0);
    let row = [39, 40, 41, 258, 259, 260].map(|x| bitmap.pixel(x, 74));
    assert_eq!(row, [WHITE, 0x0000FF, 0x00FF00, 0x00FF00, 0x0000FF, WHITE]);
}

#[test]
fn cards_can_be_small_empty_or_in_a_row() {
    let shadow = Shadow {
        color: Color::rgb(0).with_alpha(0.5),
        down: 0.0,
        blur: 40.0,
    };
    let empty = || Group::column().card().padding(4.0);
    let row = Group::row()
        .padding(40.0)
        .with(empty())
        .with(empty().with(Label::new("Một")).fill())
        .with(Group::column().card().padding(0.0));
    let bitmap = picture(&shown(row, theme(vec![shadow])), 1.5);
    // the middle card fills the row, and there is a shadow around it
    assert_eq!(bitmap.pixel(200, 65), 0x00FF00);
    let below = bitmap.pixel(200, 110) & 0xFF;
    assert!(below < 0xFF, "{below:X}");
}
