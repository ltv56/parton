//! Where rows and columns put the controls.

use std::time::Instant;

use parton_ui::{Area, Button, Group, Item, Label, Theme, Ui};

/// The places of the buttons 1, 2, 3 ... in a window of this size.
fn places(content: impl Into<Item<u32>>, size: (f32, f32)) -> Vec<Area> {
    let mut ui = Ui::new(Theme::dark());
    ui.set_size(size, Instant::now());
    ui.show(content, Instant::now());
    (1..).map_while(|id| ui.area(&id)).collect()
}

#[test]
fn the_space_above_and_below_can_be_another_one() {
    for (group, top) in [
        (Group::row().padding(20.0).padding_y(6.0), 6.0),
        (Group::row().padding_y(6.0).padding(20.0), 6.0),
        (Group::row().padding(20.0).padding_y(0.0), 0.0),
    ] {
        let inner = group.with(Button::new(1, "One"));
        let column = Group::column().gap(0.0).with(inner);
        let [one, below] = places(column.with(Button::new(2, "Below")), (500.0, 300.0))[..] else {
            panic!("two buttons")
        };
        assert_eq!((one.left, one.top), (20.0, top));
        assert_eq!(below.top, one.bottom + top);
    }
}

fn width(area: &Area) -> f32 {
    area.right - area.left
}

#[test]
fn a_row_goes_right_and_a_column_goes_down() {
    let row = Group::row()
        .padding(10.0)
        .with(Button::new(1, "One"))
        .with(Button::new(2, "Two"));
    let [one, two] = places(row, (500.0, 300.0))[..] else {
        panic!("two buttons")
    };
    assert_eq!((one.left, one.top, one.bottom), (10.0, 10.0, 46.0));
    assert_eq!((two.left, two.top), (one.right + 8.0, 10.0));

    let column = Group::column()
        .padding(10.0)
        .gap(4.0)
        .with(Button::new(1, "One"))
        .with(Button::new(2, "A longer one"));
    let [one, two] = places(column, (500.0, 300.0))[..] else {
        panic!("two buttons")
    };
    assert_eq!((one.left, one.top), (10.0, 10.0));
    assert_eq!((two.left, two.top), (10.0, 50.0));
    // Each is as wide as its own text.
    assert!(width(&two) > width(&one) + 20.0);
}

#[test]
fn groups_can_be_in_groups() {
    let row = |first| {
        Group::row()
            .with(Button::new(first, "Yes"))
            .with(Button::new(first + 1, "No"))
    };
    let content = Group::column()
        .padding(20.0)
        .gap(10.0)
        .with(row(1))
        .with(row(3));
    let places = places(content, (500.0, 300.0));
    let corners: Vec<_> = places.iter().map(|area| (area.left, area.top)).collect();
    let second = places[0].right + 8.0;
    assert_eq!(
        corners,
        [(20.0, 20.0), (second, 20.0), (20.0, 66.0), (second, 66.0)]
    );
}

#[test]
fn a_button_keeps_its_size_in_a_window_that_is_too_small() {
    let row = || {
        Group::row()
            .with(Button::new(1, "Save changes"))
            .with(Button::new(2, "Cancel"))
    };
    let (large, none) = (places(row(), (900.0, 300.0)), places(row(), (0.0, 0.0)));
    assert_eq!(large, none);
}

#[test]
fn a_window_that_is_too_low_does_not_squeeze_the_rows() {
    let content = || {
        Group::column()
            .with(Group::row().padding(20.0).with(Button::new(1, "One")))
            .with(Group::row().padding(20.0).with(Button::new(2, "Two")))
    };
    assert_eq!(
        places(content(), (300.0, 40.0)),
        places(content(), (300.0, 400.0))
    );
}

#[test]
fn a_new_size_or_theme_moves_what_is_shown() {
    let now = Instant::now();
    let mut ui = Ui::new(Theme::dark());
    let column = Group::column()
        .with(Button::new(1, "One"))
        .with(Button::new(2, "Two"));
    ui.show(column, now);
    let tall = Theme {
        button_height: 60.0,
        ..Theme::dark()
    };
    ui.set_theme(tall, now);
    assert_eq!(ui.area(&2).unwrap().top, 68.0);
    // the mouse stands still, and another button comes under it
    ui.mouse_moved(Some((5.0, 70.0)), now);
    ui.set_theme(Theme::dark(), now);
    ui.mouse_down((5.0, 50.0), now);
    assert_eq!(ui.mouse_up((5.0, 50.0), now), Some(2));
    assert_eq!(ui.area(&3), None);
}

#[test]
fn a_group_can_have_a_width_of_its_own() {
    let side = || Group::column().width(150.0).padding(10.0);
    let page = || Group::column().fill().with(Button::new(2, "Page"));
    let long = "A label that is a good deal longer than there is room for";
    for side in [
        side().with(Button::new(1, "Side")),
        side().with(Button::new(1, "Side")).with(Label::new(long)),
        side().with(Button::new(1, "Side")).fill(),
        side().with(Button::new(1, "Side")).card(),
        side().with(Button::new(1, "Side")).scroll(9),
        side().with(Button::new(1, "Side")).scroll(9).card(),
    ] {
        let row = Group::row().gap(0.0).with(side).with(page());
        let [side, page] = places(row, (400.0, 200.0))[..] else {
            panic!("two buttons")
        };
        assert_eq!((side.left, page.left), (10.0, 150.0));
    }
}

#[test]
fn a_group_keeps_its_width_when_there_is_no_room() {
    fn side() -> Group<u32> {
        Group::column().width(150.0).with(Button::new(1, "Side"))
    }
    let row = |side, width| {
        let page = Label::new("A label that is a good deal longer than there is room for");
        let row = Group::row().gap(0.0).with(side).with(page.fill());
        places(row.with(Button::new(2, "Go")), (width, 200.0))
    };
    let sides: [fn() -> Group<u32>; 3] = [side, || side().card(), || side().scroll(9)];
    for side in sides {
        assert_eq!(row(side(), 420.0)[1].right, 420.0);
        assert!(row(side(), 100.0)[1].left > 150.0);
    }
}

#[test]
fn a_group_keeps_its_width_in_a_column() {
    let narrow = Group::row()
        .width(150.0)
        .with(Group::row().fill())
        .with(Button::new(1, "Right"));
    let low = Group::column()
        .width(150.0)
        .with(Button::new(3, "Three"))
        .scroll(9);
    let column = Group::column()
        .gap(0.0)
        .with(narrow)
        .with(Button::new(2, "Below"))
        .with(low);
    let [right, below, three] = places(column, (400.0, 90.0))[..] else {
        panic!("three buttons")
    };
    assert_eq!((right.right, below.left, three.left), (150.0, 0.0, 0.0));
    assert_eq!((below.top, three.top), (36.0, 72.0));
}
