//! Controls that can't be used now.

use std::time::{Duration, Instant};

use parton::{Frame, Surface};
use parton_ui::{
    Button, Checkbox, Color, Group, Item, Key, Picker, Shadow, Slider, Switch, Theme, Ui,
};
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

#[path = "../../tests/bitmap/mod.rs"]
mod bitmap;
use bitmap::Bitmap;

/// One of each kind, with the ids 1 to 5. The picker has 4 and 5.
fn one_of_each(enabled: bool) -> [Item<u32>; 4] {
    let picker = Picker::new("Cỡ", 4).choice(4, "Nhỏ").choice(5, "Lớn");
    [
        Button::new(1, "Lưu").main().enabled(enabled).into(),
        Switch::new(2, "Tối", true).enabled(enabled).into(),
        Checkbox::new(3, "Đếm", true).enabled(enabled).into(),
        picker.enabled(enabled).into(),
    ]
}

/// The button 0 above them and the button 9 below can always be used.
fn show(ui: &mut Ui<u32>, enabled: bool, now: Instant) {
    let column = Group::column().padding(20.0).with(Button::new(0, "Trên"));
    let column = one_of_each(enabled).into_iter().fold(column, Group::with);
    ui.show(column.with(Button::new(9, "Dưới")), now);
}

fn shown(enabled: bool, now: Instant) -> Ui<u32> {
    let mut ui = Ui::new(Theme::light());
    ui.set_size((300.0, 320.0), now);
    show(&mut ui, enabled, now);
    ui
}

fn middle(ui: &Ui<u32>, id: u32) -> (f32, f32) {
    let area = ui.area(&id).unwrap();
    (
        (area.left + area.right) / 2.0,
        (area.top + area.bottom) / 2.0,
    )
}

fn picture(ui: &Ui<u32>, now: Instant) -> Bitmap {
    let bitmap = Bitmap::new(300, 320);
    let surface = Surface::new(96.0).unwrap();
    let draw = |frame: &Frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        unsafe { target.Clear(Some(&Default::default())) };
        ui.draw(frame, now)
    };
    bitmap.draw(&surface, draw).unwrap();
    bitmap
}

#[test]
fn the_mouse_does_not_reach_them() {
    let now = Instant::now();
    let (mut on, mut off) = (shown(true, now), shown(false, now));
    for id in 1..=5 {
        let at = middle(&on, id);
        assert!(on.mouse_down(at, now), "{id}");
        assert_eq!(on.mouse_up(at, now), Some(id));
        assert_eq!(middle(&off, id), at);
        picture(&off, now);
        off.mouse_moved(Some(at), now);
        assert!(!off.needs_frame(), "{id}");
        assert!(!off.mouse_down(at, now), "{id}");
        assert_eq!(off.mouse_up(at, now), None);
    }
}

#[test]
fn a_click_ends_when_the_button_goes_off() {
    let now = Instant::now();
    let mut ui = shown(true, now);
    let at = middle(&ui, 1);
    assert!(ui.mouse_down(at, now));
    show(&mut ui, false, now);
    show(&mut ui, true, now);
    assert_eq!(ui.mouse_up(at, now), None);
}

#[test]
fn the_keyboard_goes_past_them() {
    let now = Instant::now();
    let mut ui = shown(false, now);
    let mut tab = |back| {
        ui.focus_next(back);
        ui.press_focused(now)
    };
    let stops = [false, false, false, true, true].map(&mut tab);
    assert_eq!(stops, [Some(0), Some(9), Some(0), Some(9), Some(0)]);
}

/// Such as a Save button that is off while it saves.
#[test]
fn the_keyboard_keeps_its_place() {
    let now = Instant::now();
    for (id, back, next) in [(3, false, 9), (3, true, 0), (4, false, 9)] {
        let mut ui = shown(true, now);
        let at = middle(&ui, id);
        ui.mouse_down(at, now);
        ui.mouse_up(at, now);
        show(&mut ui, false, now);
        assert_eq!(ui.press_focused(now), None);
        assert_eq!(ui.key(Key::Right), None);
        show(&mut ui, true, now);
        assert_eq!(ui.press_focused(now), Some(id));
        show(&mut ui, false, now);
        ui.focus_next(back);
        assert_eq!(ui.press_focused(now), Some(next));
    }
}

#[test]
fn nothing_to_stop_at_is_fine_too() {
    let now = Instant::now();
    let mut ui = Ui::new(Theme::light());
    ui.show(Button::new(1, "Lưu").enabled(false), now);
    ui.focus_next(false);
    ui.focus_next(true);
    assert_eq!(ui.press_focused(now), None);
}

/// Over black, each colour is just darker.
#[test]
fn they_are_pale() {
    let now = Instant::now();
    let theme = Theme {
        accent: Color::rgb(0xC8C8C8),
        fill: Color::rgb(0xC8C8C8),
        main_shadows: Vec::new(),
        pill_shadows: Vec::new(),
        ..Theme::light()
    };
    let pictures = [true, false].map(|enabled| {
        let mut ui = shown(enabled, now);
        ui.set_theme(theme.clone(), now);
        // on the fill of each one, away from round corners and texts, and on the edge of the checkbox
        // the last one is on the track of the picker, above the choice
        let spots = [
            (1, 8.0, 17.0),
            (2, 14.0, 13.0),
            (3, 4.0, 6.0),
            (3, 0.0, 2.0),
            (4, 20.0, 17.0),
        ];
        let spots = spots.map(|(id, left, above_middle)| {
            let y = middle(&ui, id).1 - above_middle;
            ((ui.area(&id).unwrap().left + left) as u32, y as u32)
        });
        let bitmap = picture(&ui, now);
        spots.map(|(x, y)| bitmap.pixel(x, y) & 0xFF)
    });
    assert_eq!(pictures[0], [200; 5]);
    for pale in pictures[1] {
        assert!((83..=85).contains(&pale), "{pictures:?}");
    }
}

#[test]
fn they_throw_no_shadow() {
    let now = Instant::now();
    let shadow = Shadow {
        color: Color::rgb(0xFF0000),
        down: 0.0,
        blur: 8.0,
    };
    let red = [true, false].map(|enabled| {
        let mut ui = shown(enabled, now);
        ui.set_theme(
            Theme {
                main_shadows: vec![shadow],
                knob_shadows: vec![shadow],
                pill_shadows: vec![shadow],
                ..Theme::light()
            },
            now,
        );
        let bitmap = picture(&ui, now + Duration::from_secs(1));
        let area = ui.area(&1).unwrap();
        bitmap.pixel(area.left as u32 + 15, area.top as u32 - 2) >> 16
    });
    assert!(red[0] > 0, "{red:?}");
    assert_eq!(red[1], 0);
}

/// Windows has a colour for this in its contrast themes. Pale would be hard to read there.
#[test]
fn they_can_have_a_colour_of_their_own() {
    let now = Instant::now();
    let red = Color::rgb(0xFF0000);
    let theme = Theme {
        window: Color::rgb(0),
        fill: Color::rgb(0),
        track: Color::rgb(0),
        field: Color::rgb(0),
        on_window: red,
        on_fill: red,
        accent: red,
        on_accent: red,
        knob: red,
        handle: red,
        pill: red,
        on_pill: red,
        border: red,
        main_shadows: vec![Shadow {
            color: red,
            down: 0.0,
            blur: 8.0,
        }],
        off: Some(Color::rgb(0x00FF00)),
        ..Theme::contrast()
    };
    let [on, off] = [true, false].map(|enabled| {
        let mut ui = Ui::new(theme.clone());
        ui.set_size((300.0, 320.0), now);
        let all = one_of_each(enabled)
            .into_iter()
            .fold(Group::column(), Group::with);
        let slider = Slider::new(6, "Cỡ", 0.5).enabled(enabled);
        ui.show(all.with(slider), now);
        let bitmap = picture(&ui, now);
        let mut found = [0; 3];
        for (x, y) in (0..320).flat_map(|y| (0..300).map(move |x| (x, y))) {
            for (at, shift) in [16, 8, 0].into_iter().enumerate() {
                found[at] = found[at].max(bitmap.pixel(x, y) >> shift & 0xFF);
            }
        }
        found
    });
    assert_eq!((on, off), ([255, 0, 0], [0, 255, 0]));
}
