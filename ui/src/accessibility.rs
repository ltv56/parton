use std::ffi::c_void;

use accesskit::{
    Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, Affine, Node, NodeId,
    Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate,
};
use accesskit_windows::{Adapter, LRESULT, QueuedEvents};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::layout::{Control, Place};
use crate::list::Choosing;
use crate::menu::Open;
use crate::scroll::Scroll;
use crate::{Area, Menu, Ui, menus};

const WINDOW: NodeId = NodeId(0);
pub(crate) const CLICK: isize = 0;
pub(crate) const FOCUS: isize = 1;
/// Scroll to it.
pub(crate) const SHOW: isize = 2;
/// In the number of a slider: the other number of the message is the new value, as an `f32`.
pub(crate) const MOVE: usize = 1 << 31;

/// Tells screen readers and the like which controls a window has. It costs next to nothing until one asks.
///
/// Three things are up to the app:
/// - answer `WM_GETOBJECT` with [`answer`](Self::answer),
/// - call [`update`](Self::update) after your messages, where you also ask [`Ui::needs_frame`],
/// - call [`Ui::asked`] for the message that you picked.
pub struct Accessibility {
    hwnd: *mut c_void,
    adapter: Adapter,
    /// The state of the controls that they know, and the DPI.
    told: Option<(u64, u32)>,
}

/// Calls Windows, and Windows may call your window procedure before it returns. So first let go of
/// everything that the window procedure needs.
#[must_use = "a screen reader waits for it"]
pub struct Answer(Box<dyn FnOnce() -> LRESULT>);

/// Calls Windows, and Windows may call your window procedure before it returns. So first let go of
/// everything that the window procedure needs.
#[must_use = "a screen reader waits for them"]
pub struct Events([Option<QueuedEvents>; 2]);

struct Asker {
    hwnd: isize,
    message: u32,
}

impl Accessibility {
    /// `hwnd` is your window, and has to be there for as long as this is. Pick a `message` from
    /// `WM_APP` up, your window gets it when a screen reader wants to use a control.
    ///
    /// Call it before the window is visible, and not while handling `WM_GETOBJECT`.
    pub fn new(hwnd: *mut c_void, message: u32) -> Self {
        let asker = Asker {
            hwnd: hwnd as isize,
            message,
        };
        Self {
            hwnd,
            adapter: Adapter::new(accesskit_windows::HWND(hwnd), false, asker),
            told: None,
        }
    }

    /// For `WM_GETOBJECT`. The window procedure returns what [`Answer::send`] gives. For None, call
    /// `DefWindowProcW`.
    pub fn answer<Id: Clone + PartialEq>(
        &mut self,
        ui: &Ui<Id>,
        wparam: usize,
        lparam: isize,
    ) -> Option<Answer> {
        let mut tree = FirstTree(Some(tree(ui, self.dpi())));
        let answer = self.adapter.handle_wm_getobject(
            accesskit_windows::WPARAM(wparam),
            accesskit_windows::LPARAM(lparam),
            &mut tree,
        )?;
        Some(Answer(Box::new(|| answer.into())))
    }

    /// Says what changed since the last time, if anyone listens.
    pub fn update<Id: Clone + PartialEq>(&mut self, ui: &Ui<Id>) -> Option<Events> {
        // SAFETY: it only asks.
        let focused = unsafe { GetFocus() } == HWND(self.hwnd);
        let focus = self.adapter.update_window_focus_state(focused);
        let now = (ui.version(), self.dpi());
        let mut change = None;
        if self.told != Some(now) {
            self.told = Some(now);
            change = self.adapter.update_if_active(|| tree(ui, now.1));
        }
        (focus.is_some() || change.is_some()).then_some(Events([focus, change]))
    }

    fn dpi(&self) -> u32 {
        // SAFETY: a window that is gone gives 0.
        unsafe { GetDpiForWindow(HWND(self.hwnd)) }
    }
}

impl Answer {
    pub fn send(self) -> isize {
        (self.0)().0
    }
}

impl Events {
    pub fn raise(self) {
        self.0.into_iter().flatten().for_each(QueuedEvents::raise);
    }
}

impl ActionHandler for Asker {
    /// Comes from any thread, and the one who asks should not wait for the app.
    fn do_action(&mut self, request: ActionRequest) {
        let which = request.target_node.0 as usize;
        let (which, what) = match (request.action, request.data) {
            (Action::Click | Action::Expand | Action::Collapse, _) => (which, CLICK),
            (Action::Focus, _) => (which, FOCUS),
            (Action::ScrollIntoView, _) => (which, SHOW),
            (Action::SetValue, Some(ActionData::NumericValue(value))) => {
                (which | MOVE, (value as f32).to_bits() as isize)
            }
            _ => return,
        };
        // SAFETY: only numbers go into the message. For a window that is gone it fails.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as _)),
                self.message,
                WPARAM(which),
                LPARAM(what),
            )
        };
    }
}

struct FirstTree(Option<TreeUpdate>);

impl ActivationHandler for FirstTree {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.0.take()
    }
}

fn bounds(area: Area) -> Rect {
    Rect {
        x0: area.left.into(),
        y0: area.top.into(),
        x1: area.right.into(),
        y1: area.bottom.into(),
    }
}

/// The list with its rows, when `inner` is what is in them. `nodes` has those.
fn list_of<Id>(
    list: &Choosing<Id>,
    area: Area,
    scroll: &Scroll<Id>,
    inner: &[(NodeId, Place)],
    nodes: &[(NodeId, Node)],
) -> (Node, Vec<(NodeId, Node)>) {
    let mut node = Node::new(Role::ListBox);
    node.set_label(list.name.as_str());
    node.set_size_of_set(list.rows.count);
    node.add_action(Action::Focus);
    let mut rows = Vec::new();
    for (row, number) in list.rows.there.clone().zip(&scroll.row_numbers) {
        let id = NodeId(*number as u64);
        let place = bounds(list.row(area, row));
        let parts = inner.iter().filter(|(_, place)| place.row == Some(row));
        let parts: Vec<_> = parts.map(|(id, _)| *id).collect();
        // Its name is all that is written in it.
        let texts = parts.iter().filter_map(|id| {
            let (_, part) = nodes.iter().find(|(found, _)| found == id)?;
            part.label().or(part.value())
        });
        let texts: Vec<_> = texts.filter(|text| !text.is_empty()).collect();
        let mut option = Node::new(Role::ListBoxOption);
        option.set_label(texts.join(", "));
        option.set_children(parts);
        option.set_position_in_set(row);
        option.set_selected(list.chosen == Some(row));
        option.add_action(Action::Click);
        option.add_action(Action::Focus);
        option.add_action(Action::ScrollIntoView);
        option.set_bounds(place);
        if list.chosen == Some(row) {
            node.set_active_descendant(id);
        }
        rows.push((id, option));
    }
    node.set_children(rows.iter().map(|(id, _)| *id).collect::<Vec<_>>());
    (node, rows)
}

/// The list of an open menu, and what is in it.
fn choices_of<Id>(menu: &Menu<Id>, open: &Open<Id>) -> Vec<(NodeId, Node)> {
    let mut list = Node::new(Role::ListBox);
    list.set_label(menu.name.as_str());
    list.set_size_of_set(menu.choices.len());
    if let Some(card) = open.card {
        list.set_bounds(bounds(card));
    }
    let id = |row| NodeId(open.row_number(row) as u64);
    let rows = 0..menu.choices.len();
    list.set_children(rows.clone().map(id).collect::<Vec<_>>());
    let mut nodes = vec![(NodeId(open.number as u64), list)];
    nodes.extend(rows.map(|row| {
        let mut option = Node::new(Role::ListBoxOption);
        option.set_label(menu.choices[row].as_str());
        option.set_position_in_set(row);
        option.set_selected(menu.chosen == Some(row));
        option.add_action(Action::Click);
        option.add_action(Action::Focus);
        if let Some(card) = open.card {
            option.set_bounds(bounds(menus::row(card, row, menu.choices.len())));
        }
        (id(row), option)
    }));
    nodes
}

fn tree<Id: Clone + PartialEq>(ui: &Ui<Id>, dpi: u32) -> TreeUpdate {
    let mut window = Node::new(Role::Window);
    window.set_transform(Affine::scale(f64::from(dpi) / 96.0));
    let mut nodes = Vec::new();
    for (number, control, area, home) in ui.outline() {
        let mut node = match control {
            Control::Button(button) => {
                let mut node = Node::new(Role::Button);
                node.set_label(button.text.as_str());
                node
            }
            Control::Switch(switch) => {
                let mut node = Node::new(Role::Switch);
                node.set_label(switch.name.as_str());
                node.set_toggled(Toggled::from(switch.on));
                node
            }
            Control::Checkbox(checkbox) => {
                let mut node = Node::new(Role::CheckBox);
                node.set_label(checkbox.text.as_str());
                node.set_toggled(Toggled::from(checkbox.ticked));
                node
            }
            Control::Choice(choice) => {
                let mut node = Node::new(Role::RadioButton);
                node.set_label(choice.text.as_str());
                node.set_toggled(Toggled::from(choice.chosen));
                node
            }
            Control::Slider(slider) => {
                let mut node = Node::new(Role::Slider);
                node.set_label(slider.name.as_str());
                node.set_numeric_value(slider.value());
                if !slider.text.is_empty() {
                    node.set_value(slider.text.as_str());
                }
                let ((from, to), (small, large)) = (slider.ends(), slider.steps());
                node.set_min_numeric_value(from);
                node.set_max_numeric_value(to);
                node.set_numeric_value_step(small);
                node.set_numeric_value_jump(large);
                node
            }
            Control::Progress(progress) => {
                let mut node = Node::new(Role::ProgressIndicator);
                node.set_label(progress.name.as_str());
                // without a number it is one that has no end
                if !progress.is_endless() {
                    node.set_numeric_value(f64::from(progress.part()) * 100.0);
                    node.set_min_numeric_value(0.0);
                    node.set_max_numeric_value(100.0);
                }
                node
            }
            Control::Menu(menu) => {
                let mut node = Node::new(Role::ComboBox);
                node.set_label(menu.name.as_str());
                node.set_value(menu.text());
                let open = ui.open_menu_of(&menu.id);
                node.set_expanded(open.is_some());
                node.add_action(Action::Expand);
                node.add_action(Action::Collapse);
                if let Some(open) = open {
                    let list = NodeId(open.number as u64);
                    node.set_children([list]);
                    if let Some(row) = open.row {
                        node.set_active_descendant(NodeId(open.row_number(row) as u64));
                    }
                    nodes.extend(choices_of(menu, open));
                }
                node
            }
            // Windows tells about it. It is only here to keep the places of the others.
            Control::Field(_) => Node::new(Role::TextInput),
            Control::Rows(rows) => {
                // `list_of` says the rest
                let mut node = Node::new(Role::ListBox);
                node.set_label(rows.name.as_str());
                node
            }
            Control::Label(label) => {
                let mut node = Node::new(Role::Label);
                node.set_value(label.text.as_str());
                node
            }
            Control::Picture(picture) => {
                let mut node = Node::new(Role::Image);
                if picture.name.is_empty() {
                    node.set_hidden();
                } else {
                    node.set_label(picture.name.as_str());
                }
                node
            }
        };
        if control.is_enabled() {
            node.add_action(Action::Focus);
            node.add_action(match control {
                Control::Slider(_) => Action::SetValue,
                Control::Rows(_) => Action::Focus,
                _ => Action::Click,
            });
        } else if control.id().is_some() {
            node.set_disabled();
        }
        // the tip of a button with only a picture is its name
        if !control.tip().is_empty() && node.label() != Some(control.tip()) {
            node.set_description(control.tip());
        }
        if home.inside.is_some() {
            node.add_action(Action::ScrollIntoView);
        }
        node.set_bounds(bounds(area));
        nodes.push((NodeId(number as u64), node));
    }
    // with what each one scrolls with
    let numbers = ui
        .outline()
        .map(|(number, .., home)| (NodeId(number as u64), home));
    let mut children: Vec<_> = numbers.collect();
    // from the back, so the places of the others stay the same
    for track in ui.tracks().iter().rev() {
        let mut node = Node::new(Role::RadioGroup);
        node.set_label(track.name.as_str());
        node.set_bounds(bounds(track.area));
        if !track.enabled {
            node.set_disabled();
        }
        let id = NodeId(track.number as u64);
        let Some((_, home)) = children.get(track.choices.start).copied() else {
            continue;
        };
        let choices = children.splice(track.choices.clone(), [(id, home)]);
        node.set_children(choices.map(|(id, _)| id).collect::<Vec<_>>());
        nodes.push((id, node));
    }
    let fields = ui
        .outline()
        .filter(|(_, control, ..)| matches!(control, Control::Field(_)));
    let fields: Vec<_> = fields.map(|(number, ..)| NodeId(number as u64)).collect();
    children.retain(|(id, _)| !fields.contains(id));
    nodes.retain(|(id, _)| !fields.contains(id));
    // One that is in another comes after it.
    for (at, scroll) in ui.scrolls().iter().enumerate().rev() {
        let is_in = |(_, home): &(NodeId, Place)| home.inside == Some(at);
        let Some(first) = children.iter().position(is_in) else {
            continue;
        };
        let count = children[first..]
            .iter()
            .take_while(|child| is_in(child))
            .count();
        let list = ui
            .outline()
            .find_map(|(number, control, area, home)| match control {
                Control::Rows(rows) if home.inside == Some(at) => {
                    Some((NodeId(number as u64), rows, area))
                }
                _ => None,
            });
        let id = list.map_or(NodeId(scroll.number as u64), |(id, ..)| id);
        let inner = children.splice(first..first + count, [(id, scroll.home())]);
        let inner: Vec<_> = inner.filter(|(inner, _)| *inner != id).collect();
        let mut node = match list {
            Some((_, rows, area)) => {
                let (list, all) = list_of(rows, area, scroll, &inner, &nodes);
                nodes.retain(|(found, _)| *found != id);
                nodes.extend(all);
                list
            }
            None => {
                let mut node = Node::new(Role::ScrollView);
                node.set_children(inner.iter().map(|(id, _)| *id).collect::<Vec<_>>());
                node
            }
        };
        // What is outside of it can't be seen.
        node.set_clips_children();
        node.set_bounds(bounds(scroll.window));
        nodes.push((id, node));
    }
    window.set_children(children.into_iter().map(|(id, _)| id).collect::<Vec<_>>());
    nodes.push((WINDOW, window));
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(WINDOW)),
        tree_id: TreeId::ROOT,
        focus: ui.focused().map_or(WINDOW, |number| NodeId(number as u64)),
    }
}
