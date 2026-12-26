use parton::Motion;
use taffy::prelude::*;
use taffy::{LayoutInput, LayoutOutput, Overflow, TaffyResult};

use crate::list::{Choosing, Rows};
use crate::picker::{self, Choice, Track};
use crate::{
    Button, Checkbox, Field, Label, List, Menu, Picker, Picture, Progress, Slider, Switch,
};
use crate::{scroll, slider};

/// Where something is, in units of 1/96 inch from the top left corner of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// Something to show: a [`Button`], a [`Switch`], a [`Checkbox`], a [`Picker`], a [`Slider`], a [`Progress`],
/// a [`Field`], a [`Menu`], a [`Label`], a [`Picture`] or a [`Group`].
pub struct Item<Id>(What<Id>);

enum What<Id> {
    Control(Control<Id>),
    Picker(Picker<Id>),
    Group(Group<Id>),
    /// As high as this. A row has its number, and something in its middle.
    Slot(f32, Option<(usize, Box<Item<Id>>)>),
}

#[derive(PartialEq)]
pub(crate) enum Control<Id> {
    Button(Button<Id>),
    Switch(Switch<Id>),
    Checkbox(Checkbox<Id>),
    Choice(Choice<Id>),
    Slider(Slider<Id>),
    Progress(Progress),
    Field(Field<Id>),
    Menu(Menu<Id>),
    Label(Label),
    Picture(Picture),
    /// Behind the rows of a list.
    Rows(Choosing<Id>),
}

/// Items next to each other, or below each other.
pub struct Group<Id> {
    direction: FlexDirection,
    gap: f32,
    padding: Option<f32>,
    padding_y: Option<f32>,
    card: bool,
    fill: bool,
    width: Option<f32>,
    scroll: Option<Id>,
    /// Of a list.
    rows: Option<Rows>,
    /// The room for the scroll bar.
    bar: f32,
    items: Vec<Item<Id>>,
}

/// The places of all controls. A control is known by its number, counted from 0 in the order of the app.
pub(crate) struct Layout {
    tree: TaffyTree<Kind>,
    window: NodeId,
}

/// What the app wants to know the place of.
enum Kind {
    Control(usize),
    /// The control behind the rows of a list, and the room for its bar.
    Rows(f32),
    /// All that is in this row of a list.
    Row(usize),
    Card,
    Track,
    Scroll,
}

/// What there is to show, in the order of the app.
pub(crate) struct Content<Id> {
    pub(crate) controls: Vec<Control<Id>>,
    pub(crate) tracks: Vec<Track>,
    /// One that is in another comes after it.
    /// With the rows, when it is a list.
    pub(crate) scrolls: Vec<(Id, Option<Rows>)>,
}

#[derive(Default)]
pub(crate) struct Places {
    pub(crate) controls: Vec<Place>,
    /// One that is on another comes after it.
    pub(crate) cards: Vec<Place>,
    pub(crate) tracks: Vec<Place>,
    /// With the height of what is in it.
    pub(crate) scrolls: Vec<(Place, f32)>,
}

/// Where something is while nothing is scrolled.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Place {
    pub(crate) area: Area,
    /// The one that it scrolls with.
    pub(crate) inside: Option<usize>,
    /// When that is a list, the row that it is in. It can be higher than the row, so its place does not tell.
    pub(crate) row: Option<usize>,
}

impl Area {
    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    pub(crate) fn up(self, by: f32) -> Self {
        Self {
            top: self.top - by,
            bottom: self.bottom - by,
            ..self
        }
    }

    pub(crate) fn grown(self, by: f32) -> Self {
        Self {
            left: self.left - by,
            top: self.top - by,
            right: self.right + by,
            bottom: self.bottom + by,
        }
    }

    /// The smallest one that has both in it.
    pub(crate) fn around(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    pub(crate) fn touches(self, other: Self) -> bool {
        let both = self.both(other);
        both.left < both.right && both.top < both.bottom
    }

    /// The part that is in both. When there is none, it has no point in it.
    pub(crate) fn both(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }
}

impl<Id> Group<Id> {
    /// Next to each other, with their middles on one line.
    pub fn row() -> Self {
        Self::new(FlexDirection::Row)
    }

    /// Below each other.
    pub fn column() -> Self {
        Self::new(FlexDirection::Column)
    }

    fn new(direction: FlexDirection) -> Self {
        Self {
            direction,
            gap: 8.0,
            padding: None,
            padding_y: None,
            card: false,
            fill: false,
            width: None,
            scroll: None,
            rows: None,
            bar: scroll::BAR,
            items: Vec::new(),
        }
    }

    pub fn with(mut self, item: impl Into<Item<Id>>) -> Self {
        self.items.push(item.into());
        self
    }

    /// The space between two items. It is 8 when you don't say.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// The space around all items. When you don't say, it is 16 on a card, and else there is none.
    pub fn padding(mut self, padding: f32) -> Self {
        self.padding = Some(padding);
        self
    }

    /// The space above and below, when it is not the same as at the sides.
    pub fn padding_y(mut self, padding: f32) -> Self {
        self.padding_y = Some(padding);
        self
    }

    /// Puts them on a card, which stands out from the window.
    pub fn card(mut self) -> Self {
        self.card = true;
        self
    }

    /// Takes all the room that the others in the row leave, so what comes next is at the right edge.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// Always this wide, with its padding, like a list of pages at the side of a window. Next to this,
    /// [`fill`](Self::fill) does nothing.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Takes the height that the others leave, and when that is not enough, the user can scroll. `id` is how Parton
    /// knows how far it was, so no two may have the same. You never get it back.
    ///
    /// There is a bar at its right edge, so it keeps at least 12 free there.
    ///
    /// Pass on the wheel with [`Ui::mouse_wheel`](crate::Ui::mouse_wheel).
    pub fn scroll(mut self, id: Id) -> Self {
        self.scroll = Some(id);
        self
    }

    fn sides(&self) -> f32 {
        self.padding.unwrap_or(if self.card { 16.0 } else { 0.0 })
    }

    fn style(&self, in_column: bool) -> Style {
        let middle = self.direction == FlexDirection::Row;
        Style {
            flex_direction: self.direction,
            align_items: if middle {
                AlignItems::CENTER
            } else {
                AlignItems::STRETCH
            },
            gap: length(self.gap),
            padding: Rect {
                left: length(self.sides()),
                right: length(self.sides()),
                top: length(self.padding_y.unwrap_or(self.sides())),
                bottom: length(self.padding_y.unwrap_or(self.sides())),
            },
            ..self.room(in_column)
        }
    }

    /// What it gets of the room around it.
    fn room(&self, in_column: bool) -> Style {
        let Some(width) = self.width else {
            return room(self.fill);
        };
        Style {
            size: Size {
                width: length(width),
                height: auto(),
            },
            flex_shrink: if in_column { 1.0 } else { 0.0 },
            ..Default::default()
        }
    }
}

impl<Id: Clone> From<List<Id>> for Item<Id> {
    fn from(list: List<Id>) -> Self {
        let List {
            id,
            choice,
            rows,
            items,
            bar,
        } = list;
        let height = rows.height;
        let space = |rows: usize| Item(What::Slot(rows as f32 * height, None));
        let (above, below) = (rows.there.start, rows.count - rows.there.end);
        let slot = |(row, item)| Item(What::Slot(height, Some((row, Box::new(item)))));
        let choosing = choice.map(|(name, chosen)| Choosing {
            id: id.clone(),
            name,
            rows: rows.clone(),
            chosen,
            bar,
        });
        let mut group = Group::column().gap(0.0).scroll(id);
        let choosing = choosing.map(|rows| Item(What::Control(Control::Rows(rows))));
        group.items.extend(choosing);
        group.items.push(space(above));
        group.items.extend(rows.there.clone().zip(items).map(slot));
        group.items.push(space(below));
        group.rows = Some(rows);
        group.bar = bar;
        group.into()
    }
}

impl<Id> From<Button<Id>> for Item<Id> {
    fn from(button: Button<Id>) -> Self {
        Self(What::Control(Control::Button(button)))
    }
}

impl<Id> From<Switch<Id>> for Item<Id> {
    fn from(switch: Switch<Id>) -> Self {
        Self(What::Control(Control::Switch(switch)))
    }
}

impl<Id> From<Checkbox<Id>> for Item<Id> {
    fn from(checkbox: Checkbox<Id>) -> Self {
        Self(What::Control(Control::Checkbox(checkbox)))
    }
}

impl<Id> From<Slider<Id>> for Item<Id> {
    fn from(slider: Slider<Id>) -> Self {
        Self(What::Control(Control::Slider(slider)))
    }
}

impl<Id> From<Progress> for Item<Id> {
    fn from(progress: Progress) -> Self {
        Self(What::Control(Control::Progress(progress)))
    }
}

impl<Id> From<Field<Id>> for Item<Id> {
    fn from(field: Field<Id>) -> Self {
        Self(What::Control(Control::Field(field)))
    }
}

impl<Id> From<Menu<Id>> for Item<Id> {
    fn from(menu: Menu<Id>) -> Self {
        Self(What::Control(Control::Menu(menu)))
    }
}

impl<Id> From<Picker<Id>> for Item<Id> {
    fn from(picker: Picker<Id>) -> Self {
        Self(What::Picker(picker))
    }
}

impl<Id> From<Label> for Item<Id> {
    fn from(label: Label) -> Self {
        Self(What::Control(Control::Label(label)))
    }
}

impl<Id> From<Picture> for Item<Id> {
    fn from(picture: Picture) -> Self {
        Self(What::Control(Control::Picture(picture)))
    }
}

impl<Id> From<Group<Id>> for Item<Id> {
    fn from(group: Group<Id>) -> Self {
        Self(What::Group(group))
    }
}

impl Layout {
    pub(crate) fn new<Id: PartialEq>(content: Item<Id>) -> (Self, Content<Id>) {
        let mut tree = TaffyTree::new();
        // Whole units are not whole pixels on most screens. The drawing takes care of that.
        tree.disable_rounding();
        let mut found = Content {
            controls: Vec::new(),
            tracks: Vec::new(),
            scrolls: Vec::new(),
        };
        let content = node(&mut tree, content, true, &mut found);
        let window = tree.new_with_children(Group::<Id>::column().style(true), &[content]);
        let window = window.expect(OURS);
        (Self { tree, window }, found)
    }

    /// `measure` gets the number of a control and how wide it can be, and tells how large it wants to be.
    pub(crate) fn places(
        &mut self,
        (width, height): (f32, f32),
        mut measure: impl FnMut(usize, f32) -> (f32, f32),
    ) -> Places {
        let mut style = self.tree.style(self.window).expect(OURS).clone();
        style.size = Size::from_lengths(width, height);
        self.tree.set_style(self.window, style).expect(OURS);
        let measure = |input: LayoutInput, _, kind: Option<&mut Kind>, _: &Style| {
            let room = input.known_dimensions.width.unwrap_or_else(|| {
                let room = input.available_space.width;
                room.into_option().unwrap_or(match room {
                    AvailableSpace::MinContent => 0.0,
                    _ => f32::INFINITY,
                })
            });
            let (width, height) = match kind {
                Some(Kind::Control(at)) => measure(*at, room),
                _ => (0.0, 0.0),
            };
            LayoutOutput::from_outer_size(Size {
                width: input.known_dimensions.width.unwrap_or(width),
                height: input.known_dimensions.height.unwrap_or(height),
            })
        };
        let space = Size::MAX_CONTENT;
        let done = self
            .tree
            .compute_layout_with_measure(self.window, space, measure);
        done.expect(OURS);
        let mut places = Places::default();
        self.collect(self.window, (0.0, 0.0), (None, None), &mut places);
        places
    }

    /// For when controls want another size than before. Taffy remembers what it measured.
    pub(crate) fn measure_again(&mut self) {
        let mut nodes = vec![self.window];
        while let Some(node) = nodes.pop() {
            self.tree.mark_dirty(node).expect(OURS);
            nodes.extend(self.tree.children(node).expect(OURS));
        }
    }

    /// Goes through the tree in the same order as [`node`].
    fn collect(
        &self,
        node: NodeId,
        (left, top): (f32, f32),
        (mut inside, mut row): (Option<usize>, Option<usize>),
        places: &mut Places,
    ) {
        let layout = self.tree.layout(node).expect(OURS);
        let (left, top) = (left + layout.location.x, top + layout.location.y);
        let area = Area {
            left,
            top,
            right: left + layout.size.width,
            bottom: top + layout.size.height,
        };
        let place = Place { area, inside, row };
        match self.tree.get_node_context(node) {
            Some(Kind::Control(_)) => places.controls.push(place),
            Some(Kind::Rows(bar)) => {
                // next to the bar
                let scroll = inside.map_or(area, |at| places.scrolls[at].0.area);
                let area = Area {
                    left: scroll.left,
                    right: scroll.right - bar,
                    ..area
                };
                places.controls.push(Place { area, ..place });
            }
            Some(Kind::Row(at)) => row = Some(*at),
            Some(Kind::Card) => places.cards.push(place),
            Some(Kind::Track) => places.tracks.push(place),
            Some(Kind::Scroll) => {
                let all = self.tree.child_at_index(node, 0).expect(OURS);
                let height = self.tree.layout(all).expect(OURS).size.height;
                (inside, row) = (Some(places.scrolls.len()), None);
                places.scrolls.push((place, height));
            }
            None => {}
        }
        for child in self.tree.children(node).expect(OURS) {
            self.collect(child, (left, top), (inside, row), places);
        }
    }
}

fn leaf<Id>(
    tree: &mut TaffyTree<Kind>,
    style: Style,
    control: Control<Id>,
    found: &mut Content<Id>,
) -> TaffyResult<NodeId> {
    let kind = match control {
        Control::Rows(ref rows) => Kind::Rows(rows.bar),
        _ => Kind::Control(found.controls.len()),
    };
    found.controls.push(control);
    tree.new_leaf_with_context(style, kind)
}

/// As wide as it needs, also in a column.
fn no_wider(in_column: bool) -> Style {
    Style {
        align_self: in_column.then_some(AlignSelf::START),
        ..Default::default()
    }
}

fn room(fill: bool) -> Style {
    if !fill {
        return Style::default();
    }
    Style {
        flex_grow: 1.0,
        flex_basis: length(0.0),
        ..Default::default()
    }
}

/// Taffy only fails for a node of another tree.
const OURS: &str = "the node is from this tree";

fn node<Id: PartialEq>(
    tree: &mut TaffyTree<Kind>,
    item: Item<Id>,
    in_column: bool,
    found: &mut Content<Id>,
) -> NodeId {
    let made = match item.0 {
        What::Control(control) => {
            let style = match &control {
                Control::Label(label) => room(label.fill),
                // Behind all the others. Taffy finds no good width for it, that is up to `collect`.
                Control::Rows(Choosing { rows, .. }) => Style {
                    position: Position::Absolute,
                    inset: Rect {
                        top: length(0.0),
                        ..Rect::auto()
                    },
                    size: Size {
                        width: auto(),
                        height: length(rows.count as f32 * rows.height),
                    },
                    ..Default::default()
                },
                // from side to side in a column, and what is left in a row
                Control::Slider(_) | Control::Progress(_) | Control::Field(_) => Style {
                    min_size: Size {
                        width: length(slider::SMALLEST),
                        height: auto(),
                    },
                    ..room(!in_column)
                },
                _ => no_wider(in_column),
            };
            leaf(tree, style, control, found)
        }
        What::Picker(picker) => {
            let first = found.controls.len();
            let mut chosen = None;
            let mut choices = Vec::new();
            for (at, (id, text)) in picker.choices.into_iter().enumerate() {
                let is_chosen = id == picker.chosen;
                if is_chosen {
                    chosen = Some(at);
                }
                let choice = Choice {
                    id,
                    text,
                    chosen: is_chosen,
                    enabled: picker.enabled,
                };
                let style = Style {
                    flex_shrink: 0.0,
                    ..Default::default()
                };
                let made = leaf(tree, style, Control::Choice(choice), found);
                choices.push(made.expect(OURS));
            }
            found.tracks.push(Track {
                name: picker.name,
                enabled: picker.enabled,
                choices: first..found.controls.len(),
                chosen,
                number: 0,
                home: Place::default(),
                area: Area::default(),
                at: Motion::new(chosen.unwrap_or(0) as f32),
                behind: Motion::new(chosen.unwrap_or(0) as f32),
            });
            let style = Style {
                padding: length(picker::GAP),
                flex_shrink: 0.0,
                ..no_wider(in_column)
            };
            let made = tree.new_with_children(style, &choices).expect(OURS);
            tree.set_node_context(made, Some(Kind::Track))
                .map(|()| made)
        }
        What::Slot(height, item) => {
            let style = Style {
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::CENTER,
                size: Size {
                    width: auto(),
                    height: length(height),
                },
                flex_shrink: 0.0,
                ..Default::default()
            };
            let row = item.as_ref().map(|(row, _)| Kind::Row(*row));
            let item = item.map(|(_, item)| node(tree, *item, true, found));
            let made = tree.new_with_children(style, item.as_slice()).expect(OURS);
            tree.set_node_context(made, row).map(|()| made)
        }
        What::Group(group) => {
            let (mut style, sides) = (group.style(in_column), group.sides());
            let room = group.room(in_column);
            let before = found.scrolls.len();
            let scrolls = group.scroll.is_some();
            let rows = group.rows;
            let bar = group.bar;
            found.scrolls.extend(group.scroll.map(|id| (id, rows)));
            let column = group.direction == FlexDirection::Column;
            let items = group.items.into_iter();
            let items: Vec<_> = items.map(|item| node(tree, item, column, found)).collect();
            // It can be as high as it wants.
            if scrolls {
                style.size.width = auto();
                style.flex_shrink = 0.0;
                // so nothing is under the bar
                style.padding.right = length(sides.max(bar));
            }
            // What scrolls takes the height that is left, so all around it do that too.
            let around = |style: Style| Style {
                flex_grow: if in_column { 1.0 } else { style.flex_grow },
                // Too high at first, and then it shrinks. Where there is no end to the height, all of it is seen.
                flex_basis: if in_column { auto() } else { style.flex_basis },
                align_self: Some(AlignSelf::STRETCH),
                min_size: Size {
                    width: style.min_size.width,
                    height: length(0.0),
                },
                ..style
            };
            if found.scrolls.len() > before && !scrolls {
                style = around(style);
            }
            let mut made = tree.new_with_children(style, &items).expect(OURS);
            if scrolls {
                let style = around(Style {
                    flex_direction: FlexDirection::Column,
                    overflow: taffy::Point {
                        x: Overflow::Hidden,
                        y: Overflow::Hidden,
                    },
                    ..room
                });
                made = tree.new_with_children(style.clone(), &[made]).expect(OURS);
                tree.set_node_context(made, Some(Kind::Scroll)).expect(OURS);
                if group.card {
                    // the card stays, and what is on it moves
                    made = tree.new_with_children(style, &[made]).expect(OURS);
                }
            }
            if group.card {
                tree.set_node_context(made, Some(Kind::Card)).expect(OURS);
            }
            Ok(made)
        }
    };
    made.expect(OURS)
}
