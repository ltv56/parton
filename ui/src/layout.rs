use taffy::prelude::*;
use taffy::{LayoutInput, LayoutOutput};

use crate::{Button, Label};

/// Where something is, in units of 1/96 inch from the top left corner of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// Something to show: a [`Button`], a [`Label`] or a [`Group`].
pub struct Item<Id>(What<Id>);

enum What<Id> {
    Control(Control<Id>),
    Group(Group<Id>),
}

pub(crate) enum Control<Id> {
    Button(Button<Id>),
    Label(Label),
}

/// Items next to each other, or below each other.
pub struct Group<Id> {
    direction: FlexDirection,
    gap: f32,
    padding: f32,
    fill: bool,
    items: Vec<Item<Id>>,
}

/// The places of all controls. A control is known by its number, counted from 0 in the order of the app.
pub(crate) struct Layout {
    tree: TaffyTree<usize>,
    window: NodeId,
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
            padding: 0.0,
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

    /// The space around all items. There is none when you don't say.
    pub fn padding(mut self, padding: f32) -> Self {
        self.padding = padding;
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
            padding: length(self.padding),
            ..room(self.fill)
        }
    }
}

impl<Id> From<Button<Id>> for Item<Id> {
    fn from(button: Button<Id>) -> Self {
        Self(What::Control(Control::Button(button)))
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
    /// Also returns the controls in `content`, in their order.
    pub(crate) fn new<Id>(content: Item<Id>) -> (Self, Vec<Control<Id>>) {
        let mut tree = TaffyTree::new();
        // Whole units are not whole pixels on most screens. The drawing takes care of that.
        tree.disable_rounding();
        let mut controls = Vec::new();
        let content = node(&mut tree, content, true, &mut controls);
        let window = tree.new_with_children(Group::<Id>::column().style(), &[content]);
        let window = window.expect(OURS);
        (Self { tree, window }, controls)
    }

    /// `measure` gets the number of a control and how wide it can be, and tells how large it wants to be.
    pub(crate) fn places(
        &mut self,
        (width, height): (f32, f32),
        mut measure: impl FnMut(usize, f32) -> (f32, f32),
    ) -> Vec<Area> {
        let mut style = self.tree.style(self.window).expect(OURS).clone();
        style.size = Size::from_lengths(width, height);
        self.tree.set_style(self.window, style).expect(OURS);
        let measure = |input: LayoutInput, _, control: Option<&mut usize>, _: &Style| {
            let room = input.known_dimensions.width.unwrap_or_else(|| {
                let room = input.available_space.width;
                room.into_option().unwrap_or(match room {
                    AvailableSpace::MinContent => 0.0,
                    _ => f32::INFINITY,
                })
            });
            let (width, height) = control.map_or((0.0, 0.0), |at| measure(*at, room));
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
        let mut places = Vec::new();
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
    fn collect(&self, node: NodeId, (left, top): (f32, f32), places: &mut Vec<Area>) {
        let layout = self.tree.layout(node).expect(OURS);
        let (left, top) = (left + layout.location.x, top + layout.location.y);
        if self.tree.get_node_context(node).is_some() {
            places.push(Area {
                left,
                top,
                right: left + layout.size.width,
                bottom: top + layout.size.height,
            });
        }
        for child in self.tree.children(node).expect(OURS) {
            self.collect(child, (left, top), places);
        }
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

fn node<Id>(
    tree: &mut TaffyTree<usize>,
    item: Item<Id>,
    in_column: bool,
    controls: &mut Vec<Control<Id>>,
) -> NodeId {
    let made = match item.0 {
        What::Control(control) => {
            let style = match &control {
                Control::Button(_) => Style {
                    // as wide as its text, also in a column
                    align_self: in_column.then_some(AlignSelf::START),
                    ..Default::default()
                },
                Control::Label(label) => room(label.fill),
            };
            controls.push(control);
            tree.new_leaf_with_context(style, controls.len() - 1)
        }
        What::Group(group) => {
            let style = group.style();
            let column = group.direction == FlexDirection::Column;
            let items = group.items.into_iter();
            let items: Vec<_> = items
                .map(|item| node(tree, item, column, controls))
                .collect();
            tree.new_with_children(style, &items)
        }
    };
    made.expect(OURS)
}
