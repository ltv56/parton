use parton::Motion;
use taffy::prelude::*;
use taffy::{LayoutInput, LayoutOutput, TaffyResult};

use crate::picker::{self, Choice, Track};
use crate::slider;
use crate::{Button, Checkbox, Field, Label, Picker, Progress, Slider, Switch};

/// Where something is, in units of 1/96 inch from the top left corner of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// Something to show: a [`Button`], a [`Switch`], a [`Checkbox`], a [`Picker`], a [`Slider`], a [`Progress`], a [`Field`], a [`Label`] or a
/// [`Group`].
pub struct Item<Id>(What<Id>);

enum What<Id> {
    Control(Control<Id>),
    Picker(Picker<Id>),
    Group(Group<Id>),
}

pub(crate) enum Control<Id> {
    Button(Button<Id>),
    Switch(Switch<Id>),
    Checkbox(Checkbox<Id>),
    Choice(Choice<Id>),
    Slider(Slider<Id>),
    Progress(Progress),
    Field(Field<Id>),
    Label(Label),
}

/// Items next to each other, or below each other.
pub struct Group<Id> {
    direction: FlexDirection,
    gap: f32,
    padding: Option<f32>,
    card: bool,
    fill: bool,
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
    Card,
    Track,
}

/// What there is to show, in the order of the app.
pub(crate) struct Content<Id> {
    pub(crate) controls: Vec<Control<Id>>,
    pub(crate) tracks: Vec<Track>,
}

#[derive(Default)]
pub(crate) struct Places {
    pub(crate) controls: Vec<Area>,
    /// One that is on another comes after it.
    pub(crate) cards: Vec<Area>,
    pub(crate) tracks: Vec<Area>,
}

impl Area {
    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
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
            card: false,
            fill: false,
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

    fn style(&self) -> Style {
        let middle = self.direction == FlexDirection::Row;
        Style {
            flex_direction: self.direction,
            align_items: if middle {
                AlignItems::CENTER
            } else {
                AlignItems::STRETCH
            },
            gap: length(self.gap),
            padding: length(self.padding.unwrap_or(if self.card { 16.0 } else { 0.0 })),
            ..room(self.fill)
        }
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
        };
        let content = node(&mut tree, content, true, &mut found);
        let window = tree.new_with_children(Group::<Id>::column().style(), &[content]);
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
        self.collect(self.window, (0.0, 0.0), &mut places);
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
    fn collect(&self, node: NodeId, (left, top): (f32, f32), places: &mut Places) {
        let layout = self.tree.layout(node).expect(OURS);
        let (left, top) = (left + layout.location.x, top + layout.location.y);
        let area = Area {
            left,
            top,
            right: left + layout.size.width,
            bottom: top + layout.size.height,
        };
        match self.tree.get_node_context(node) {
            Some(Kind::Control(_)) => places.controls.push(area),
            Some(Kind::Card) => places.cards.push(area),
            Some(Kind::Track) => places.tracks.push(area),
            None => {}
        }
        for child in self.tree.children(node).expect(OURS) {
            self.collect(child, (left, top), places);
        }
    }
}

fn leaf<Id>(
    tree: &mut TaffyTree<Kind>,
    style: Style,
    control: Control<Id>,
    found: &mut Content<Id>,
) -> TaffyResult<NodeId> {
    found.controls.push(control);
    tree.new_leaf_with_context(style, Kind::Control(found.controls.len() - 1))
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
                area: Area::default(),
                at: Motion::new(chosen.unwrap_or(0) as f32),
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
        What::Group(group) => {
            let style = group.style();
            let column = group.direction == FlexDirection::Column;
            let items = group.items.into_iter();
            let items: Vec<_> = items.map(|item| node(tree, item, column, found)).collect();
            let made = tree.new_with_children(style, &items);
            if group.card {
                let made = made.as_ref().expect(OURS);
                tree.set_node_context(*made, Some(Kind::Card)).expect(OURS);
            }
            made
        }
    };
    made.expect(OURS)
}
