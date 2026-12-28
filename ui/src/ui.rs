use std::cell::Cell;
use std::time::{Duration, Instant};

use parton::{Frame, Motion, Spring};
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ROUNDED_RECT, ID2D1DCRenderTarget, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows::core::Result;
use windows_text::{FontWeight, LineSpacing, TextFormat, TextLayout, Trimming, WordWrapping};

use crate::accessibility::{CLICK, FOCUS, MOVE, SHOW};
use crate::flow;
use crate::layout::{Control, Layout, Place};
use crate::list::{Choosing, Rows};
use crate::menu::{self, Menu, Open};
use crate::picker::{self, Choice, Track};
use crate::scroll::{self, Scroll};
use crate::shadow::{Shadows, reach, scale};
use crate::stale::Stale;
use crate::text::{ONE_LINE, Text};
use crate::tip::Tip;
use crate::{
    Area, Checkbox, Field, Icon, Item, Label, List, Shadow, Slider, Switch, Theme, checkbox, field,
    icon, progress, slider, switch,
};

const SIDE: f32 = 15.0;
/// How far apart the lines of an ordinary text are. A bit more than the font wants is easier to read.
const LINES: f32 = 1.085;
/// Shadows and the line around the focus don't go further out than this.
const REACH: f32 = 64.0;
const HOVER: Duration = Duration::from_millis(150);
/// How much smaller a button gets while it is held down.
const SQUEEZE: f32 = 0.06;
/// Goes past the target once, just enough to see.
const PRESS: Spring = Spring {
    stiffness: 420.0,
    damping: 25.0,
};

/// How much is left of the colours of something that can't be used now.
pub(crate) const PALE: f32 = 0.42;
/// How long a progress line takes to get to where it is now.
const FILL: Duration = Duration::from_millis(250);
/// How fast a button goes down when a key presses it. With `PRESS` it gets about as small as with the mouse.
const TAP: f32 = 40.0;
const BORDER: f32 = 1.0;
const FOCUS_GAP: f32 = 2.0;
const FOCUS_WIDTH: f32 = 2.0;
/// How far the line goes past the control, and one more for the pixels at its edge.
const RING: f32 = FOCUS_GAP + FOCUS_WIDTH + 1.0;

/// The controls of one window.
///
/// Tell it what the mouse and the keyboard do, and it tells you which button was clicked. It has no timer: ask
/// [`needs_frame`](Self::needs_frame) when to draw again.
///
/// Places are in units of 1/96 inch from the top left corner of the window. Laying out text panics when
/// DirectWrite fails.
pub struct Ui<Id> {
    theme: Theme,
    /// The same for what can't be used now, when it is not only pale.
    off: Option<Theme>,
    layout: Option<Layout>,
    /// The size of the window.
    size: (f32, f32),
    cards: Vec<Place>,
    tracks: Vec<Track>,
    /// One that is in another comes after it.
    scrolls: Vec<Scroll<Id>>,
    shadows: Shadows,
    shown: Vec<Shown<Id>>,
    /// None when it is not over the window.
    mouse: Option<(f32, f32)>,
    /// The mouse button went down on this one, and did not come up yet.
    held: Option<Id>,
    /// How far the mouse was from the middle of the knob when it took a slider.
    grip: f32,
    /// The mouse has the bar of this one, and how far below its top.
    bar: Option<(Id, f32)>,
    /// The mouse is on the bar of this one.
    lit_bar: Option<usize>,
    /// The mouse went down on the × of the field that is held.
    clearing: bool,
    /// The user wants this one to be empty, until [`Fields`](crate::Fields) asks.
    clear: Option<Id>,
    /// Where the user wants a slider, until the app asks.
    wanted: Option<(Id, f64)>,
    /// The row that the user wants in a list, until the app asks.
    wanted_row: Option<(Id, usize)>,
    /// The row under the mouse, and the number of its list.
    hot: Option<(usize, usize)>,
    tip: Option<Tip>,
    menu: Option<Open<Id>>,
    /// The user did something with the mouse last, and not with the keyboard.
    mouse_last: bool,
    /// Where the keyboard is.
    focus: Option<Id>,
    /// Only after the user touched the keyboard: with the mouse, the ring is in the way.
    focus_shown: bool,
    /// Scroll to it at the next look.
    reveal: bool,
    /// The keyboard is on this window, and not on another one.
    active: bool,
    /// The keyboard is in a field, which is a window of its own.
    typing: bool,
    stale: Stale,
    /// How long the lines without an end have been going, and when that was.
    going: (Duration, Option<Instant>),
    /// Goes up when there is something new to tell a screen reader.
    version: u64,
    /// The number for the next control that was not there before.
    next: usize,
}

/// A key that some controls use, see [`Ui::key`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
}

/// A control with its place.
struct Shown<Id> {
    control: Control<Id>,
    /// Stands for it outside of the app, and is not used again.
    number: usize,
    text: Text,
    home: Place,
    /// Where it is now, after all scrolling.
    area: Area,
    /// The part of the window where it can be seen. None for all of it.
    window: Option<Area>,
    look: Look,
}

/// A control that was there until now.
struct Old<Id> {
    control: Control<Id>,
    number: usize,
    /// None when the new one has it.
    text: Cell<Option<Text>>,
    /// One of the new ones goes on with it.
    taken: Cell<bool>,
    look: Look,
    area: Area,
    window: Option<Area>,
    /// With everything that was drawn around it.
    around: Area,
}

impl<Id> Old<Id> {
    fn new(shown: Shown<Id>, theme: &Theme) -> Self {
        Self {
            around: shown.around(theme),
            control: shown.control,
            number: shown.number,
            text: Cell::new(Some(shown.text)),
            taken: Cell::new(false),
            look: shown.look,
            area: shown.area,
            window: shown.window,
        }
    }
}

/// Where the cards and the like are.
#[derive(PartialEq)]
struct Frames {
    cards: Vec<Place>,
    tracks: Vec<Area>,
    /// What can be seen of each one, how far up it moves what is in it, and what the user takes hold of.
    scrolls: Vec<(Area, f32, Option<Area>)>,
}

/// What every control needs to draw itself.
#[derive(Clone, Copy)]
pub(crate) struct Canvas<'a> {
    pub(crate) target: &'a ID2D1DCRenderTarget,
    pub(crate) theme: &'a Theme,
    pub(crate) shadows: &'a Shadows,
    pub(crate) now: Instant,
    /// Its size.
    pub(crate) window: (f32, f32),
    /// For all colours. Less than 1 for what can't be used now.
    pub(crate) opacity: f32,
}

impl Canvas<'_> {
    /// Something pale throws no shadow, it would be darker than the thing itself.
    pub(crate) fn cast(&self, shape: D2D_RECT_F, radius: f32, all: &[Shadow]) -> Result<()> {
        if self.opacity < 1.0 {
            return Ok(());
        }
        let mut all = all.iter();
        all.try_for_each(|shadow| self.shadows.draw(self.target, shape, radius, *shadow))
    }
}

/// How a control is between two states.
#[derive(Clone, Copy)]
pub(crate) struct Look {
    hovered: bool,
    pressed: bool,
    /// A search with a text. For others nobody asks.
    pub(crate) filled: bool,
    /// From 0 to 1.
    pub(crate) hover: Motion,
    /// From 0 to 1, and a bit past them.
    pub(crate) press: Motion,
    /// The same, for what can be on. For a slider it is where the knob is.
    pub(crate) on: Motion,
    /// The same for the drop behind the knob of a switch.
    pub(crate) behind: Motion,
}

impl<Id: Clone + PartialEq> Ui<Id> {
    pub fn new(theme: Theme) -> Self {
        Self {
            off: theme.turned_off(),
            theme,
            layout: None,
            size: (0.0, 0.0),
            cards: Vec::new(),
            tracks: Vec::new(),
            scrolls: Vec::new(),
            shadows: Shadows::default(),
            shown: Vec::new(),
            mouse: None,
            held: None,
            grip: 0.0,
            bar: None,
            lit_bar: None,
            clearing: false,
            clear: None,
            wanted: None,
            wanted_row: None,
            hot: None,
            tip: None,
            menu: None,
            mouse_last: true,
            focus: None,
            focus_shown: false,
            reveal: false,
            active: true,
            typing: false,
            stale: Stale::all(),
            going: (progress::still(), None),
            version: 0,
            next: 1,
        }
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// For when the user chose another look.
    pub fn set_theme(&mut self, theme: Theme, now: Instant) {
        // Windows says that some setting changed far more often than it is this one.
        if self.theme == theme {
            return;
        }
        for shown in &mut self.shown {
            shown.text = lay_out(&shown.control, &theme);
        }
        self.close_menu(now);
        self.off = theme.turned_off();
        self.theme = theme;
        // it has the old font
        self.tip = None;
        if let Some(layout) = &mut self.layout {
            layout.measure_again();
        }
        self.place(now);
    }

    /// The width and the height of what the window shows, in units of 1/96 inch. For `WM_SIZE` and
    /// `WM_DPICHANGED`, and before the first frame.
    pub fn set_size(&mut self, size: (f32, f32), now: Instant) {
        if self.size != size {
            self.close_menu(now);
            self.size = size;
            self.place(now);
        }
    }

    /// Where a control is. None when it is not shown.
    pub fn area(&self, id: &Id) -> Option<Area> {
        self.find(id).map(|shown| shown.area)
    }

    /// Finds the place for everything, and draws it there.
    fn place(&mut self, now: Instant) {
        self.arrange(now);
        self.changed();
        self.follow_mouse(now);
    }

    fn arrange(&mut self, now: Instant) {
        let Some(layout) = &mut self.layout else {
            return;
        };
        let (shown, theme) = (&mut self.shown, &self.theme);
        let places = layout.places(self.size, |at, room| shown[at].measure(room, theme));
        for (shown, home) in self.shown.iter_mut().zip(places.controls) {
            shown.home = home;
            let area = home.area;
            // It may have been asked about another width last.
            let width = area.right - area.left;
            match shown.control {
                Control::Label(_) => shown.text.set_width(width),
                Control::Checkbox(_) => {
                    let width = (width - checkbox::TEXT).max(0.0);
                    shown.text.set_width(width);
                }
                _ => {}
            }
        }
        self.cards = places.cards;
        for (track, home) in self.tracks.iter_mut().zip(places.tracks) {
            track.home = home;
        }
        for (scroll, (home, content)) in self.scrolls.iter_mut().zip(places.scrolls) {
            scroll.place(home, content);
        }
        self.settle(now);
    }

    /// Everything that has a place of its own and is no control.
    fn frames(&self) -> Frames {
        let scrolls = self.scrolls.iter();
        Frames {
            cards: self.cards.clone(),
            tracks: self.tracks.iter().map(|track| track.area).collect(),
            scrolls: scrolls
                .map(|scroll| (scroll.window, scroll.up, scroll.thumb()))
                .collect(),
        }
    }

    /// After [`show`](Self::show): draws again what is not the same as `before`. When something moved, that is
    /// everything.
    fn touch_changes(&self, before: &[Old<Id>], tracks: &[Track], frames: &Frames) {
        let pairs = || before.iter().zip(&self.shown);
        let stayed = before.len() == self.shown.len()
            && pairs().all(|(old, new)| {
                (old.number, old.area, old.window) == (new.number, new.area, new.window)
            })
            && *frames == self.frames();
        if !stayed {
            return self.stale.add_all();
        }
        for (old, new) in pairs().filter(|(old, new)| old.control != new.control) {
            if let (Control::Rows(before), Control::Rows(after)) = (&old.control, &new.control)
                && before.rows == after.rows
                // without one the focus is around all of it
                && before.chosen.is_some() == after.chosen.is_some()
            {
                for row in [before.chosen, after.chosen].into_iter().flatten() {
                    self.touch_row(new, row);
                }
                continue;
            }
            self.touch(old.around);
            self.touch(new.around(&self.theme));
        }
        for (old, new) in tracks.iter().zip(&self.tracks) {
            if (&old.choices, old.chosen, old.enabled) != (&new.choices, new.chosen, new.enabled) {
                self.touch(self.around_track(new));
            }
        }
    }

    /// Moves everything to where it is `now`, with what the user scrolled.
    fn settle(&mut self, now: Instant) {
        for at in 0..self.scrolls.len() {
            let (outer, scroll) = self.scrolls.split_at_mut(at);
            scroll[0].settle(outer, now);
        }
        let scrolls = &self.scrolls;
        let up = |home: Place| home.area.up(home.inside.map_or(0.0, |at| scrolls[at].up));
        for shown in &mut self.shown {
            shown.area = up(shown.home);
            shown.window = shown.home.inside.map(|at| scrolls[at].window);
        }
        for track in &mut self.tracks {
            track.area = up(track.home);
        }
    }

    /// Says what there is from now on. Call it again when something changes.
    ///
    /// A button with an `id` that was there before goes on with what it was doing.
    pub fn show(&mut self, content: impl Into<Item<Id>>, now: Instant) {
        let frames = self.frames();
        // where the keyboard goes when it was on something in a row that is not there any more
        let list = self.focus_at().and_then(|focus| self.row_of(focus));
        let list = list.and_then(|(list, _)| self.shown[list].id().cloned());
        let before = std::mem::take(&mut self.shown).into_iter();
        let before: Vec<_> = before.map(|shown| Old::new(shown, &self.theme)).collect();
        let tracks = std::mem::take(&mut self.tracks);
        let (layout, content) = Layout::new(content.into());
        let of_kind = |kind: fn(&Control<Id>) -> bool| {
            let before = before.iter();
            before.filter(move |old: &&Old<Id>| kind(&old.control))
        };
        let mut labels = of_kind(|old| matches!(old, Control::Label(_)));
        let mut pictures = of_kind(|old| matches!(old, Control::Picture(_)));
        let mut lines = of_kind(|old| matches!(old, Control::Progress(_)));
        let shown = content.controls.into_iter().map(|control| {
            let old = match &control {
                // They have no name, so the first one stays the first one.
                Control::Label(_) => labels.next(),
                Control::Picture(_) => pictures.next(),
                Control::Progress(_) => lines.next(),
                // Two should not have the same `id`. When they do, they still need two numbers.
                _ => before
                    .iter()
                    .find(|old| old.control.id() == control.id() && !old.taken.replace(true)),
            };
            let on = control.part();
            let (number, mut look) =
                old.map_or((self.next, Look::new(on)), |old| (old.number, old.look));
            match old {
                Some(old) if old.control.part() == on => {}
                // It is under the mouse, not on its way there.
                Some(_) if control.as_slider().is_some() && self.held.as_ref() == control.id() => {
                    look.on = Motion::new(on);
                }
                Some(_) if matches!(control, Control::Progress(_)) => {
                    look.on.ease_to(on, FILL, now);
                }
                Some(_) => {
                    look.on.swing_to(on, PRESS, now);
                    if self.theme.flowing && matches!(control, Control::Switch(_)) {
                        look.behind.swing_to(on, flow::BEHIND, now);
                    } else {
                        look.behind = Motion::new(on);
                    }
                }
                None => self.next += 1,
            }
            // To lay it out again takes most of the time here, and most texts stay as they are.
            let kept = old
                .filter(|old| writing(&old.control, &self.theme) == writing(&control, &self.theme))
                .and_then(|old| old.text.take());
            Shown {
                text: kept.unwrap_or_else(|| lay_out(&control, &self.theme)),
                control,
                number,
                home: Place::default(),
                area: Area::default(),
                window: None,
                look,
            }
        });
        self.shown = shown.collect();
        self.tracks = content.tracks;
        let mut scrolls = Vec::new();
        for (id, rows) in content.scrolls {
            let scroll = Scroll::new(id, rows, &self.scrolls, &scrolls, &mut self.next);
            scrolls.push(scroll);
        }
        self.scrolls = scrolls;
        for track in &mut self.tracks {
            // It is the one from before when it has the same first choice.
            let old = tracks.iter().find(|old| {
                !track.choices.is_empty()
                    && old.choices.len() == track.choices.len()
                    && before[old.choices.start].number == self.shown[track.choices.start].number
            });
            let Some(old) = old else {
                track.number = self.next;
                self.next += 1;
                continue;
            };
            track.number = old.number;
            if let (Some(_), Some(chosen)) = (old.chosen, track.chosen) {
                (track.at, track.behind) = (old.at, old.behind);
                if old.chosen != track.chosen {
                    track.at.swing_to(chosen as f32, PRESS, now);
                    if self.theme.flowing {
                        track.behind.swing_to(chosen as f32, flow::BEHIND, now);
                    } else {
                        track.behind = Motion::new(chosen as f32);
                    }
                }
            }
        }
        self.layout = Some(layout);
        // One that went away can't be clicked when it comes back. The focus stays on one that can't be used
        // for a while, so the user does not lose their place.
        self.held = self.held.take().filter(|id| {
            let held = self.find(id);
            held.is_some_and(|held| held.control.is_enabled())
        });
        self.focus = self.focus.take().filter(|id| self.has(id));
        self.focus = self.focus.take().or(list.filter(|id| self.has(id)));
        self.wanted_row = self.wanted_row.take().filter(|(id, row)| {
            let count = match self.find(id).map(|shown| &shown.control) {
                Some(Control::Rows(rows)) => rows.rows.count,
                Some(Control::Menu(menu)) => menu.choices.len(),
                _ => 0,
            };
            *row < count
        });
        if let Some(open) = &self.menu {
            let shown = self.shown.iter().find(|shown| shown.id() == Some(&open.id));
            let old = before.iter().find(|old| old.control.id() == Some(&open.id));
            let choices = |control: Option<&Control<Id>>| match control {
                Some(Control::Menu(menu)) if menu.enabled => Some(menu.choices.clone()),
                _ => None,
            };
            let now_there = choices(shown.map(|shown| &shown.control));
            // the numbers of its rows only fit the choices it had
            if now_there.is_none() || now_there != choices(old.map(|old| &old.control)) {
                self.close_menu(now);
            }
        }
        self.wanted = self.wanted.take().filter(|(id, _)| self.has(id));
        self.arrange(now);
        self.touch_changes(&before, &tracks, &frames);
        self.version += 1;
        self.follow_mouse(now);
    }

    /// Many rows of the same height, for [`show`](Self::show). It calls `row` only for those that can be seen now and a
    /// few more, so a list of a hundred thousand takes no longer than one of twenty. `id` is how Parton knows how
    /// far it was, as for [`Group::scroll`](crate::Group::scroll).
    ///
    /// When the user scrolls on, [`wants_rows`](Self::wants_rows) tells you to show again.
    pub fn list<R: Into<Item<Id>>>(
        &self,
        id: Id,
        count: usize,
        height: f32,
        row: impl FnMut(usize) -> R,
    ) -> List<Id> {
        let old = self.scrolls.iter().find(|scroll| scroll.id == id);
        let seen = match old {
            Some(scroll) => scroll.rows_seen(count, height),
            // The first time it can't be higher than the window.
            None => Rows::seen(count, height, 0.0, self.size.1),
        };
        let there = Rows::with_more(count, seen);
        let items = there.clone().map(row).map(Into::into).collect();
        let rows = Rows {
            count,
            height,
            there,
        };
        List {
            id,
            choice: None,
            rows,
            items,
            bar: scroll::BAR,
        }
    }

    /// Whether a [`List`] has rows to show that it did not have at the last [`show`](Self::show). Ask after
    /// [`tick`](Self::tick), and then show again.
    pub fn wants_rows(&self) -> bool {
        self.scrolls.iter().any(Scroll::wants_rows)
    }

    /// For `WM_MOUSEMOVE`, and with None for `WM_MOUSELEAVE`.
    pub fn mouse_moved(&mut self, to: Option<(f32, f32)>, now: Instant) {
        // Windows also tells where it is when it did not move: when another window goes away, for one. So the first
        // place does not count.
        self.mouse_last |= self.mouse.is_some() && to.is_some() && to != self.mouse;
        self.mouse = to;
        self.slide();
        self.drag_bar(now);
        self.follow_mouse(now);
    }

    fn drag_bar(&mut self, now: Instant) {
        if let (Some((id, grip)), Some((_, y))) = (&self.bar, self.mouse)
            && let Some(scroll) = self.scrolls.iter_mut().find(|scroll| scroll.id == *id)
        {
            scroll.drag(y, *grip, now);
            self.move_on(now);
        }
    }

    fn bar_under_mouse(&self) -> Option<usize> {
        let mouse = self.mouse?;
        self.scrolls
            .iter()
            .rposition(|scroll| scroll.is_on_bar(mouse))
    }

    /// For `WM_MOUSEWHEEL`, with the upper half of its `wparam`. Windows tells the place on the screen, so take it
    /// through `ScreenToClient` first. True when there is something to scroll. It takes a moment to get there: call [`tick`](Self::tick) before each frame.
    pub fn mouse_wheel(&mut self, at: (f32, f32), turned: i16, now: Instant) -> bool {
        if self.held.is_some() || self.bar.is_some() || self.menu.is_some() {
            return false;
        }
        // the innermost one first, and at its end the one around it
        let mut next = self
            .scrolls
            .iter()
            .rposition(|scroll| scroll.window.contains(at));
        while let Some(at) = next {
            if self.scrolls[at].wheel(turned, now) {
                self.hide_tip();
                self.move_on(now);
                return true;
            }
            next = self.scrolls[at].outer();
        }
        false
    }

    fn scroll_to_focus(&mut self, now: Instant) {
        if let Some(at) = self.focus_at() {
            let row = self.as_rows(at).map(|rows| rows.chosen);
            if row != Some(None) {
                self.scroll_to(at, row.flatten(), now);
            }
        }
    }

    /// `row` is for a list.
    fn scroll_to(&mut self, control: usize, row: Option<usize>, now: Instant) {
        let shown = &self.shown[control];
        let Place {
            mut area,
            mut inside,
            ..
        } = shown.home;
        if let (Control::Rows(rows), Some(row)) = (&shown.control, row) {
            area = rows.row(area, row);
        }
        while let Some(at) = inside {
            area = self.scrolls[at].reveal(area, now);
            inside = self.scrolls[at].outer();
        }
    }

    /// Scrolls to where it should be `now`.
    fn move_on(&mut self, now: Instant) {
        if !self.scrolls.iter().any(Scroll::is_moving) {
            return;
        }
        for scroll in self.scrolls.iter().filter(|scroll| scroll.is_moving()) {
            self.touch(scroll.window);
        }
        self.touch_tip();
        self.settle(now);
        self.touch_tip();
        self.follow_mouse(now);
        if !self.scrolls.iter().any(Scroll::is_moving) {
            // Now it is worth telling a screen reader.
            self.version += 1;
        }
    }

    /// For `WM_LBUTTONDOWN`. True when it is on a control or a scroll bar. Call `SetCapture` then, to hear of it when
    /// the mouse button comes up outside the window.
    pub fn mouse_down(&mut self, at: (f32, f32), now: Instant) -> bool {
        self.mouse = Some(at);
        self.mouse_last = true;
        self.hide_tip();
        if self.close_menu(now) {
            // that was all it was for
            return false;
        }
        if let Some(bar) = self.bar_under_mouse() {
            let scroll = &mut self.scrolls[bar];
            self.bar = scroll.take(at.1, now).map(|grip| (scroll.id.clone(), grip));
            self.move_on(now);
            self.follow_mouse(now);
            return true;
        }
        self.held = self.under_mouse().cloned();
        self.clearing = self.clear_under_mouse().is_some();
        if self.held.is_some() {
            self.set_focus(self.held.clone(), false);
        }
        if let Some((list, row)) = self.row_under_mouse()
            && self.held.as_ref() == self.shown[list].id()
        {
            self.want_row(list, row);
        }
        if let Some((slider, area)) = self.held_slider() {
            self.grip = slider.grip(at.0, area);
            self.slide();
        }
        self.follow_mouse(now);
        self.held.is_some()
    }

    /// For `WM_LBUTTONUP`. Returns the control that was clicked: the mouse went down and came up on it. For a
    /// slider it means that the user let go of it, wherever that was. Ask for [`new_value`](Self::new_value) before you
    /// save it: the mouse may have moved it just now.
    pub fn mouse_up(&mut self, at: (f32, f32), now: Instant) -> Option<Id> {
        self.mouse = Some(at);
        self.slide();
        self.drag_bar(now);
        self.bar = None;
        let clicked = self.over().filter(|over| self.held.as_ref() == Some(*over));
        let clear = self
            .clear_under_mouse()
            .filter(|id| self.clearing && clicked == Some(*id))
            .cloned();
        // Any other click into a field only puts the keyboard there.
        let clicked = clicked.filter(|id| !self.fields().any(|(field, ..)| field.id == **id));
        // The user chose the row when the mouse went down.
        let clicked = clicked.filter(|id| self.rows(id).is_none());
        let clicked = clicked.cloned();
        self.clear = clear;
        self.held = None;
        self.follow_mouse(now);
        clicked.filter(|id| !self.open_menu(id, now))
    }

    /// For `WM_CAPTURECHANGED`: something else took the mouse, so nothing gets clicked. Call it after
    /// [`mouse_up`](Self::mouse_up) too if you like, it does nothing then.
    pub fn mouse_lost(&mut self, now: Instant) {
        self.held = None;
        self.bar = None;
        self.follow_mouse(now);
    }

    /// Ask after your messages, before [`needs_frame`](Self::needs_frame). Something can be about to happen without
    /// a message: something scrolls on, a tip shows up when the mouse rests for a while, or a line goes on. Then it
    /// returns how long to wait at most, before you ask again. With None there is nothing to wait for.
    pub fn tick(&mut self, now: Instant) -> Option<Duration> {
        let tip = self.tick_tip(now);
        let lines = self.tick_lines(now);
        tip.into_iter().chain(lines).min()
    }

    /// Takes the lines without an end one step further.
    fn tick_lines(&mut self, now: Instant) -> Option<Duration> {
        let (right, bottom) = self.size;
        let window = Area {
            left: 0.0,
            top: 0.0,
            right,
            bottom,
        };
        let endless = self.shown.iter().filter(|shown| shown.is_endless());
        let seen = endless.map(|shown| shown.window.map_or(shown.area, |of| shown.area.both(of)));
        let seen: Vec<_> = seen.filter(|area| area.touches(window)).collect();
        if seen.is_empty() || !parton::animations_enabled() {
            self.going.1 = None;
            return None;
        }
        let gone = self.going.1.map(|last| now.saturating_duration_since(last));
        if let Some(gone) = gone.filter(|gone| *gone < progress::STEP) {
            return Some(progress::STEP - gone);
        }
        self.going = (self.going.0 + gone.unwrap_or_default(), Some(now));
        for area in seen {
            self.touch(area);
        }
        Some(progress::STEP)
    }

    fn tick_tip(&mut self, now: Instant) -> Option<Duration> {
        if std::mem::take(&mut self.reveal) {
            self.scroll_to_focus(now);
        }
        self.move_on(now);
        if self.held.is_some() || self.bar.is_some() {
            return None;
        }
        let was_there = self.tip_area();
        let old = self.tip.take();
        let was_shown = old.as_ref().is_some_and(Tip::is_shown);
        let Some(shown) = self.with_tip() else {
            if let Some(area) = was_there {
                self.touch(area);
            }
            return None;
        };
        let (number, text) = (shown.number, shown.control.tip());
        let mut tip = match old {
            Some(tip) if tip.is_for(number, text) => tip,
            _ => Tip::new(number, text, was_shown, now),
        };
        let wait = tip.wait(&self.theme, now);
        self.tip = Some(tip);
        let there = self.tip_area();
        if there != was_there {
            for area in [was_there, there].into_iter().flatten() {
                self.touch(area);
            }
        }
        wait
    }

    /// The control that should show its tip.
    fn with_tip(&self) -> Option<&Shown<Id>> {
        let shown = if self.mouse_last {
            let mouse = self.mouse?;
            // what is in a row lies on the list
            self.shown.iter().rfind(|shown| shown.is_at(mouse))
        } else {
            let focus = self.focus_at().filter(|_| self.focus_shown && self.active);
            focus.map(|at| &self.shown[at])
        };
        shown.filter(|shown| !shown.control.tip().is_empty())
    }

    /// Until the mouse or the keyboard goes to something else.
    fn hide_tip(&mut self) {
        let Some(shown) = self.with_tip() else {
            return;
        };
        let mut tip = Tip::new(shown.number, shown.control.tip(), false, Instant::now());
        tip.go();
        self.touch_tip();
        self.tip = Some(tip);
    }

    /// Where the user moved a [`Slider`](crate::Slider). Ask after your messages, where you also ask
    /// [`needs_frame`](Self::needs_frame): a mouse sends many messages between two frames, and only the last
    /// place counts. Then call [`show`](Self::show) with the new value.
    pub fn new_value(&mut self) -> Option<(Id, f64)> {
        self.wanted.take()
    }

    /// The row that the user chose in a [`List`] with [`chosen`](List::chosen) or in a [`Menu`], and the `id` of that
    /// one. Ask when you ask for [`new_value`](Self::new_value), and call [`show`](Self::show) with it.
    pub fn new_row(&mut self) -> Option<(Id, usize)> {
        self.wanted_row.take()
    }

    /// For `WM_SETFOCUS`, and with false for `WM_KILLFOCUS`. The line around the control that has the keyboard
    /// is only there while keys go to this window.
    pub fn set_active(&mut self, active: bool) {
        if self.active != active {
            self.close_menu(Instant::now());
            self.active = active;
            self.touch_focus();
        }
    }

    /// For the Tab key, `back` when Shift is down. Goes to the next button, in the order of
    /// [`show`](Self::show), and from the last one to the first.
    pub fn focus_next(&mut self, back: bool) {
        self.mouse_last = false;
        self.close_menu(Instant::now());
        // A picker counts as one, the arrow keys go through its choices.
        let is_stop = |at: &usize| match self.track_of(*at) {
            Some(track) => *at == track.choices.start + track.chosen.unwrap_or(0),
            None => true,
        };
        let stops = (0..self.shown.len())
            .filter(|at| self.shown[*at].control.is_enabled())
            .filter(is_stop)
            // of all rows in a list, only the chosen one
            .filter(|at| {
                self.row_of(*at).is_none_or(|(list, row)| {
                    self.as_rows(list).and_then(|rows| rows.chosen) == Some(row)
                })
            });
        let here = self.focus_at().map(|focus| match self.track_of(focus) {
            Some(track) => track.choices.clone(),
            None => focus..focus + 1,
        });
        let stops: Vec<_> = stops.collect();
        let next = match (here, back) {
            (Some(here), false) => stops.iter().find(|stop| **stop >= here.end),
            (Some(here), true) => stops.iter().rfind(|stop| **stop < here.start),
            (None, _) => None,
        };
        let around = if back { stops.last() } else { stops.first() };
        let Some(next) = next.or(around) else {
            return;
        };
        let next = self.shown[*next].id().cloned();
        self.set_focus(next, true);
    }

    /// For the other keys that controls use, in `WM_KEYDOWN`.
    ///
    /// On a [`Picker`](crate::Picker) it goes to another choice, and returns that one as if it was clicked. On a
    /// [`Slider`](crate::Slider) it returns None, and [`new_value`](Self::new_value) has the new value. It
    /// returns None everywhere else too, and scrolls when there is something to scroll.
    pub fn key(&mut self, key: Key) -> Option<Id> {
        self.mouse_last = false;
        self.hide_tip();
        if let Some((menu, _, row)) = self.menu() {
            if let Some(row) = menu.after(row, key) {
                self.point_to(Some(row));
            }
            return None;
        }
        let Some(at) = self.focus_at() else {
            self.scroll_with(key, None);
            return None;
        };
        let shown = &self.shown[at];
        if let (Control::Menu(menu), Key::Up | Key::Down) = (&shown.control, key) {
            let id = menu.id.clone();
            self.set_focus(Some(id.clone()), true);
            self.open_menu(&id, Instant::now());
            return None;
        }
        if let Some(slider) = shown.control.as_slider() {
            if slider.enabled && self.held.is_none() {
                // Keys can come faster than the app asks.
                let mut slider = slider.clone();
                if let Some((id, value)) = &self.wanted
                    && *id == slider.id
                {
                    slider = slider.at(*value);
                }
                let (id, value) = (slider.id.clone(), slider.after(key));
                self.set_focus(Some(id.clone()), true);
                self.want(id, value);
            }
            return None;
        }
        let Some(track) = self.track_of(at) else {
            let inside = shown.home.inside;
            if !self.go_to_row(at, key) {
                self.scroll_with(key, inside);
            }
            return None;
        };
        let choices = track.choices.clone();
        let next = match key {
            Key::Left | Key::Up => at.checked_sub(1)?,
            Key::Right | Key::Down => at + 1,
            Key::Home => choices.start,
            Key::End => choices.end - 1,
            Key::PageUp | Key::PageDown => {
                self.scroll_with(key, self.shown[at].home.inside);
                return None;
            }
        };
        if next == at {
            return None;
        }
        if !choices.contains(&next) || !self.shown[next].control.is_enabled() {
            return None;
        }
        let next = self.shown[next].id().cloned();
        self.set_focus(next.clone(), true);
        next
    }

    /// Whether a key does something here, also when it is at the end of its way. None is Enter or the Space key.
    pub(crate) fn uses(&self, key: Option<Key>) -> bool {
        if self.menu.is_some() {
            return true;
        }
        let focus = self.focus_at();
        let control = focus.map(|at| &self.shown[at].control);
        let slides = control.is_some_and(|control| control.as_slider().is_some());
        let Some(key) = key else {
            return control.is_some_and(|control| {
                control.is_enabled() && !slides && !matches!(control, Control::Field(_))
            });
        };
        let sideways = matches!(key, Key::Left | Key::Right);
        let page = matches!(key, Key::PageUp | Key::PageDown);
        if slides || !page && focus.is_some_and(|at| self.track_of(at).is_some()) {
            return true;
        }
        if matches!(control, Some(Control::Menu(_))) && matches!(key, Key::Up | Key::Down) {
            return true;
        }
        let list = focus.map(|at| self.row_of(at).map_or(at, |(list, _)| list));
        if list
            .and_then(|list| self.as_rows(list))
            .is_some_and(|rows| rows.rows.count > 0)
        {
            return !sideways;
        }
        !sideways && self.can_scroll(focus.and_then(|at| self.shown[at].home.inside))
    }

    /// Whether there is something to scroll for [`scroll_with`](Self::scroll_with).
    fn can_scroll(&self, inside: Option<usize>) -> bool {
        let mut next = inside.or((!self.scrolls.is_empty()).then_some(0));
        while let Some(at) = next {
            if self.scrolls[at].thumb().is_some() {
                return true;
            }
            next = self.scrolls[at].outer();
        }
        false
    }

    /// From a list, or from something in one of its rows. Returns whether the key is for the list.
    fn go_to_row(&mut self, focus: usize, key: Key) -> bool {
        let (list, row) = match self.row_of(focus) {
            Some((list, row)) => (list, Some(row)),
            None => (focus, None),
        };
        let shown = &self.shown[list];
        let Some(rows) = self.as_rows(list) else {
            return false;
        };
        // Keys can come faster than the app asks.
        let wanted = self.wanted_row.as_ref().filter(|(id, _)| *id == rows.id);
        let from = row.or(wanted.map(|(_, row)| *row)).or(rows.chosen);
        let room = shown
            .window
            .map_or(0.0, |window| window.bottom - window.top);
        let Some(to) = rows.after(from, key, room) else {
            return false;
        };
        let id = rows.id.clone();
        self.set_focus(Some(id), true);
        self.want_row(list, to);
        true
    }

    fn want_row(&mut self, list: usize, row: usize) {
        let Some(rows) = self.as_rows(list) else {
            return;
        };
        self.wanted_row = (rows.chosen != Some(row)).then(|| (rows.id.clone(), row));
        // Only a part of it may be seen.
        self.reveal = true;
    }

    /// With a key that the control has no use for. When it is not `inside` of one, the first one gets the key.
    fn scroll_with(&mut self, key: Key, inside: Option<usize>) {
        let mut next = inside.or((!self.scrolls.is_empty()).then_some(0));
        while let Some(at) = next {
            if self.scrolls[at].key(key, Instant::now()) {
                return;
            }
            next = self.scrolls[at].outer();
        }
    }

    /// With the place of each one, and the part of the window where it is seen.
    pub(crate) fn fields(&self) -> impl Iterator<Item = (&Field<Id>, Area, Option<Area>)> {
        self.shown.iter().filter_map(|shown| match &shown.control {
            Control::Field(field) => Some((field, shown.area, shown.window)),
            _ => None,
        })
    }

    pub(crate) fn focus(&self) -> Option<&Id> {
        self.focus.as_ref()
    }

    /// The Tab key or the app put it there, not the mouse.
    pub(crate) fn focus_from_keys(&self) -> bool {
        self.focus_shown
    }

    /// The user clicked into it.
    pub(crate) fn focus_field(&mut self, id: &Id) {
        if self.focus.as_ref() != Some(id) && self.has(id) {
            self.set_focus(Some(id.clone()), false);
        }
    }

    /// As with the Tab key.
    pub(crate) fn go_to(&mut self, id: &Id) {
        if self.has(id) {
            self.set_focus(Some(id.clone()), true);
        }
    }

    /// The user writes there, but it may be scrolled away.
    pub(crate) fn show_focus(&mut self) {
        self.reveal = true;
        self.touch_focus();
    }

    /// Whether there is something to delete in a search.
    pub(crate) fn set_filled(&mut self, id: &Id, filled: bool) {
        let shown = self.shown.iter_mut().find(|shown| shown.id() == Some(id));
        if let Some(shown) = shown.filter(|shown| shown.look.filled != filled) {
            // the mouse may still be there when it comes back
            shown.look = Look {
                filled,
                ..Look::new(0.0)
            };
            self.stale.add(field::clear_area(shown.area), self.size);
        }
    }

    pub(crate) fn take_clear(&mut self) -> Option<Id> {
        self.clear.take().filter(|id| self.has(id))
    }

    /// The search with the × under the mouse.
    fn clear_under_mouse(&self) -> Option<&Id> {
        let (id, mouse) = (self.under_mouse()?, self.mouse?);
        let shown = self.find(id)?;
        let is_search = matches!(&shown.control, Control::Field(field) if field.kind.search);
        let on_it = shown.look.filled && field::clear_area(shown.area).contains(mouse);
        (is_search && on_it).then_some(id)
    }

    pub(crate) fn set_typing(&mut self, typing: bool) {
        if self.typing != typing {
            self.typing = typing;
            self.touch_focus();
        }
    }

    fn focus_at(&self) -> Option<usize> {
        let focus = self.focus.as_ref()?;
        self.shown
            .iter()
            .position(|shown| shown.id() == Some(focus))
    }

    fn as_rows(&self, control: usize) -> Option<&Choosing<Id>> {
        match &self.shown[control].control {
            Control::Rows(rows) => Some(rows),
            _ => None,
        }
    }

    fn rows(&self, id: &Id) -> Option<&Choosing<Id>> {
        match &self.find(id)?.control {
            Control::Rows(rows) => Some(rows),
            _ => None,
        }
    }

    /// The list that this control is in, and in which row. Only for a list with a chosen row.
    fn row_of(&self, control: usize) -> Option<(usize, usize)> {
        let home = self.shown[control].home;
        let inside = home.inside?;
        // It comes before all that is in it.
        let list = self.shown[..control].iter().rposition(|shown| {
            shown.home.inside == Some(inside) && matches!(shown.control, Control::Rows(_))
        })?;
        Some((list, home.row?))
    }

    /// The list and the row there. Also when the mouse is on something in that row.
    fn row_under_mouse(&self) -> Option<(usize, usize)> {
        if self.bar.is_some() || self.bar_under_mouse().is_some() {
            return None;
        }
        let mouse = self.mouse?;
        let is_there =
            |shown: &Shown<Id>| matches!(shown.control, Control::Rows(_)) && shown.is_at(mouse);
        let list = self.shown.iter().rposition(is_there)?;
        let row = self.as_rows(list)?.row_at(self.shown[list].area, mouse.1)?;
        Some((list, row))
    }

    fn touch_row(&self, list: &Shown<Id>, row: usize) {
        if let Control::Rows(rows) = &list.control {
            let area = rows.row(list.area, row).grown(1.0);
            self.touch(list.window.map_or(area, |window| area.both(window)));
        }
    }

    /// The picker that has this control as one of its choices.
    fn track_of(&self, control: usize) -> Option<&Track> {
        let mut tracks = self.tracks.iter();
        tracks.find(|track| track.choices.contains(&control))
    }

    /// For the Enter and the Space key. Returns the button that has the focus. One that is held with the
    /// mouse is not clicked twice. For a [`List`] it means the chosen row. Ask for [`new_row`](Self::new_row) first: an
    /// arrow key may have come just before.
    pub fn press_focused(&mut self, now: Instant) -> Option<Id> {
        self.mouse_last = false;
        self.hide_tip();
        if let Some(open) = &self.menu {
            match open.row {
                Some(row) => self.choose(row, now),
                None => self.close_menu(now),
            };
            return None;
        }
        let id = self.focus.clone().filter(|_| self.held.is_none())?;
        let control = &self.find(&id)?.control;
        let is_field = matches!(control, Control::Field(_));
        if !control.is_enabled() || control.as_slider().is_some() || is_field {
            return None;
        }
        self.set_focus(Some(id.clone()), true);
        if let Some(shown) = self.shown.iter_mut().find(|shown| shown.id() == Some(&id))
            && !matches!(shown.control, Control::Rows(_))
        {
            shown.look.press.kick(TAP, PRESS, now);
        }
        self.touch_focus();
        Some(id).filter(|id| !self.open_menu(id, now))
    }

    /// For the Escape key. Closes the [`Menu`] that is open. False when there is none, so the key is for the app.
    pub fn escape(&mut self, now: Instant) -> bool {
        self.close_menu(now)
    }

    /// For `WM_CHAR`. On a [`Menu`] it goes to the choice that begins with what the user writes, and opens it. False
    /// when the letter is for the app.
    pub fn letter(&mut self, letter: char, now: Instant) -> bool {
        // these come from keys that did something already
        if letter.is_control() || letter == ' ' {
            return false;
        }
        if self.menu.is_none() {
            let Some(id) = self.focus.clone().filter(|_| self.held.is_none()) else {
                return false;
            };
            let enabled = self
                .find(&id)
                .is_some_and(|shown| shown.control.is_enabled());
            if !enabled || !self.open_menu(&id, now) {
                return false;
            }
        }
        let Some(mut open) = self.menu.take() else {
            // it has no choices
            return true;
        };
        if let Some(Control::Menu(menu)) = self.find(&open.id).map(|shown| &shown.control) {
            open.write(letter, &menu.choices, now);
        }
        self.menu = Some(open);
        self.mouse_last = false;
        self.version += 1;
        true
    }

    /// The menu that is open, where its button is, and the row that the mouse or the keyboard is on.
    pub(crate) fn menu(&self) -> Option<(&Menu<Id>, Area, Option<usize>)> {
        let open = self.menu.as_ref()?;
        let shown = self.find(&open.id)?;
        match &shown.control {
            Control::Menu(menu) => Some((menu, shown.area, open.row)),
            _ => None,
        }
    }

    pub(crate) fn open_menu_of(&self, id: &Id) -> Option<&Open<Id>> {
        self.menu.as_ref().filter(|open| open.id == *id)
    }

    /// The list of the open menu is here now.
    pub(crate) fn menu_at(&mut self, card: Option<Area>) {
        if let Some(open) = &mut self.menu
            && open.card != card
        {
            open.card = card;
            self.version += 1;
        }
    }

    /// False when it is no menu.
    fn open_menu(&mut self, id: &Id, now: Instant) -> bool {
        let Some(Control::Menu(menu)) = self.find(id).map(|shown| &shown.control) else {
            return false;
        };
        if !menu.choices.is_empty() {
            let count = menu.choices.len();
            let row = menu.chosen.filter(|row| *row < count);
            let id = id.clone();
            self.turn_arrow(&id, 1.0, now);
            let number = self.next;
            self.next += 1 + count;
            self.menu = Some(Open {
                id,
                row,
                number,
                card: None,
                written: None,
            });
            self.version += 1;
        }
        true
    }

    /// False when none is open.
    pub(crate) fn close_menu(&mut self, now: Instant) -> bool {
        let Some(open) = self.menu.take() else {
            return false;
        };
        self.turn_arrow(&open.id, 0.0, now);
        self.version += 1;
        true
    }

    fn turn_arrow(&mut self, id: &Id, to: f32, now: Instant) {
        if let Some(shown) = self.shown.iter_mut().find(|shown| shown.id() == Some(id)) {
            shown.look.on.swing_to(to, PRESS, now);
            let around = shown.around(&self.theme);
            self.touch(around);
        }
    }

    pub(crate) fn point_to(&mut self, row: Option<usize>) {
        if let Some(open) = &mut self.menu
            && open.row != row
        {
            open.row = row;
            self.version += 1;
        }
    }

    pub(crate) fn size(&self) -> (f32, f32) {
        self.size
    }

    /// The mouse holds a scroll bar.
    pub(crate) fn has_bar(&self) -> bool {
        self.bar.is_some()
    }

    pub(crate) fn row_at_mouse(&self) -> Option<usize> {
        self.row_under_mouse().map(|(_, row)| row)
    }

    /// Scrolls a list to one of its rows. `at_once` when nobody saw it yet.
    pub(crate) fn reveal_row(
        &mut self,
        list: &Id,
        row: Option<usize>,
        at_once: bool,
        now: Instant,
    ) {
        let Some(at) = self.shown.iter().position(|shown| shown.id() == Some(list)) else {
            return;
        };
        if let Some(row) = row {
            self.scroll_to(at, Some(row), now);
        }
        if at_once {
            self.scrolls.iter_mut().for_each(Scroll::arrive);
            self.settle(now);
        }
    }

    /// The user wants this row of the menu that is open.
    pub(crate) fn choose(&mut self, row: usize, now: Instant) -> bool {
        if let Some((menu, ..)) = self.menu() {
            self.wanted_row = (menu.chosen != Some(row)).then(|| (menu.id.clone(), row));
        }
        self.close_menu(now)
    }

    /// For the message that you gave to [`Accessibility`](crate::Accessibility), with its `wparam` and
    /// `lparam`. Returns the control that a screen reader clicked. It can move a slider too, see
    /// [`new_value`](Self::new_value).
    pub fn asked(&mut self, wparam: usize, lparam: isize, now: Instant) -> Option<Id> {
        // Any program can send the message, so there may be no such control.
        let (wparam, moved) = (wparam & !MOVE, wparam & MOVE != 0);
        if let Some((list, row)) = self.row_with(wparam) {
            match lparam {
                SHOW => {
                    self.scroll_to(list, Some(row), now);
                    self.move_on(now);
                }
                CLICK | FOCUS => {
                    self.set_focus(self.shown[list].id().cloned(), true);
                    self.want_row(list, row);
                }
                _ => {}
            }
            return None;
        }
        if let Some((menu, ..)) = self.menu()
            && let Some(open) = &self.menu
            && let Some(row) = (0..menu.choices.len()).find(|row| open.row_number(*row) == wparam)
        {
            match lparam {
                CLICK => {
                    self.choose(row, now);
                }
                _ => self.point_to(Some(row)),
            }
            return None;
        }
        let at = self.shown.iter().position(|shown| shown.number == wparam)?;
        if lparam == SHOW && !moved {
            self.scroll_to(at, None, now);
            self.move_on(now);
            return None;
        }
        let shown = &self.shown[at];
        if !shown.control.is_enabled() {
            return None;
        }
        let id = shown.id()?.clone();
        if moved {
            let value = f64::from(f32::from_bits(lparam as u32));
            let slider = shown.control.as_slider().filter(|_| value.is_finite())?;
            let value = slider.closest(value);
            self.want(id, value);
            return None;
        }
        match lparam {
            CLICK => {
                let was_open = self.open_menu_of(&id).is_some();
                self.close_menu(now);
                self.set_focus(Some(id), true);
                if was_open {
                    return None;
                }
                self.press_focused(now)
            }
            FOCUS => {
                self.set_focus(Some(id), true);
                None
            }
            _ => None,
        }
    }

    /// The list with a chosen row that has a row with this number, and which one.
    fn row_with(&self, number: usize) -> Option<(usize, usize)> {
        self.scrolls.iter().enumerate().find_map(|(at, scroll)| {
            let row = scroll.row_numbers.iter().position(|row| *row == number)?;
            let list = self.shown.iter().position(|shown| {
                shown.home.inside == Some(at) && matches!(shown.control, Control::Rows(_))
            })?;
            Some((list, scroll.rows.as_ref()?.there.start + row))
        })
    }

    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    pub(crate) fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    /// The number and the place of each control, now and while nothing is scrolled.
    pub(crate) fn outline(&self) -> impl Iterator<Item = (usize, &Control<Id>, Area, Place)> {
        let shown = self.shown.iter();
        shown.map(|shown| (shown.number, &shown.control, shown.area, shown.home))
    }

    pub(crate) fn scrolls(&self) -> &[Scroll<Id>] {
        &self.scrolls
    }

    /// None for a field: that is a window of its own.
    pub(crate) fn focused(&self) -> Option<usize> {
        let shown = self.find(self.focus.as_ref()?)?;
        (!matches!(shown.control, Control::Field(_))).then_some(shown.number)
    }

    fn find(&self, id: &Id) -> Option<&Shown<Id>> {
        self.shown.iter().find(|shown| shown.id() == Some(id))
    }

    fn changed(&mut self) {
        self.version += 1;
        self.stale.add_all();
    }

    /// The next frame draws this again.
    fn touch(&self, area: Area) {
        self.stale.add(area, self.size);
    }

    fn touch_focus(&self) {
        let Some(at) = self.focus_at() else {
            return;
        };
        self.touch(match self.track_of(at) {
            Some(track) => self.around_track(track),
            None => self.shown[at].around(&self.theme),
        });
    }

    fn touch_tip(&self) {
        if let Some(area) = self.tip_area() {
            self.touch(area);
        }
    }

    fn tip_area(&self) -> Option<Area> {
        let tip = self.tip.as_ref()?;
        let mut shown = self.shown.iter();
        let control = shown.find(|shown| shown.number == tip.number)?;
        let area = tip.area(control.area, self.size)?;
        Some(area.grown(1.0))
    }

    /// With everything that is drawn around it.
    fn around_track(&self, track: &Track) -> Area {
        let reach = reach(&self.theme.pill_shadows).max(RING);
        let area = track.area.grown(reach);
        match track.home.inside {
            Some(at) => area.both(self.scrolls[at].window),
            None => area,
        }
    }

    fn has(&self, id: &Id) -> bool {
        self.find(id).is_some()
    }

    fn set_focus(&mut self, focus: Option<Id>, shown: bool) {
        self.reveal |= shown;
        if self.focus != focus || self.focus_shown != shown {
            self.touch_focus();
            self.focus = focus;
            self.focus_shown = shown;
            self.touch_focus();
            self.version += 1;
        }
    }

    /// Whether the last frame is out of date, or something in it was still moving. Ask it after your
    /// messages, and wait for a [`FrameTimer`](parton::FrameTimer) before you draw. Most messages of the
    /// mouse change nothing, so don't draw for each of them.
    ///
    /// It stays true until you draw. So don't wait for frames while the window is hidden or minimized.
    pub fn needs_frame(&self) -> bool {
        !self.stale.is_none()
    }

    /// The part of the window that the next frame has to draw: left, top, right and bottom in pixels. None when
    /// [`needs_frame`](Self::needs_frame) is false. `scale` is 1 at 96 DPI.
    ///
    /// Give it to `InvalidateRect`, and draw what `BeginPaint` returns with
    /// [`Surface::draw_part`](parton::Surface::draw_part). That takes far less time than the whole window. You can
    /// always draw the whole window instead.
    pub fn stale(&self, scale: f32) -> Option<[i32; 4]> {
        // so an edge at a whole pixel stays there
        const ALMOST: f32 = 0.01;
        let area = self.stale.area(self.size)?;
        let down = |place: f32| (place * scale + ALMOST).floor() as i32;
        let up = |place: f32| (place * scale - ALMOST).ceil() as i32;
        Some([
            down(area.left),
            down(area.top),
            up(area.right),
            up(area.bottom),
        ])
    }

    /// The mouse can leave a slider while it moves the knob, up and down too.
    fn over(&self) -> Option<&Id> {
        if self.held_slider().is_some() {
            return self.held.as_ref();
        }
        self.under_mouse()
    }

    fn held_slider(&self) -> Option<(&Slider<Id>, Area)> {
        let held = self.find(self.held.as_ref()?)?;
        held.control.as_slider().map(|slider| (slider, held.area))
    }

    /// Takes the knob to the mouse.
    fn slide(&mut self) {
        if let Some((x, _)) = self.mouse
            && let Some((slider, area)) = self.held_slider()
        {
            let (id, value) = (slider.id.clone(), slider.value_at(x - self.grip, area));
            self.want(id, value);
        }
    }

    fn want(&mut self, id: Id, value: f64) {
        let there = self.find(&id).and_then(|shown| shown.control.as_slider());
        let there = there.is_some_and(|slider| slider.value() == value);
        self.wanted = (!there).then_some((id, value));
    }

    fn under_mouse(&self) -> Option<&Id> {
        if self.bar.is_some() || self.bar_under_mouse().is_some() {
            return None;
        }
        let mouse = self.mouse?;
        // what is in a row comes after the list
        let mut over = self
            .shown
            .iter()
            .rev()
            .filter(|shown| shown.is_at(mouse) && shown.control.is_enabled());
        over.find_map(Shown::id)
    }

    /// Sends every button to where it should be, now that something about the mouse changed.
    fn follow_mouse(&mut self, now: Instant) {
        let bar = match &self.bar {
            Some((id, _)) => self.scrolls.iter().position(|scroll| scroll.id == *id),
            None => self.bar_under_mouse().filter(|_| self.held.is_none()),
        };
        if self.lit_bar != bar {
            for at in [self.lit_bar, bar].into_iter().flatten() {
                if let Some(scroll) = self.scrolls.get(at) {
                    self.touch(scroll.bar());
                }
            }
            self.lit_bar = bar;
        }
        let hot = self.row_under_mouse();
        // While something else is held, the rows do not light up.
        let hot = hot.filter(|(list, _)| {
            self.held.is_none() || self.held.as_ref() == self.shown[*list].id()
        });
        let hot = hot.map(|(list, row)| (self.shown[list].number, row));
        if self.hot != hot {
            for (list, row) in [self.hot, hot].into_iter().flatten() {
                if let Some(list) = self.shown.iter().find(|shown| shown.number == list) {
                    self.touch_row(list, row);
                }
            }
            self.hot = hot;
        }
        let (over, clear) = (self.over().cloned(), self.clear_under_mouse().cloned());
        for shown in &mut self.shown {
            let id = shown.id();
            // a list lights up one row
            if id.is_none() || matches!(shown.control, Control::Rows(_)) {
                continue;
            }
            let is_field = matches!(shown.control, Control::Field(_));
            let held = self.held.as_ref() == id && (!is_field || self.clearing);
            // only the × of a field
            let over = if is_field { &clear } else { &over };
            // While one is held, the others do not light up.
            let hovered = over.as_ref() == id && (held || self.held.is_none());
            if shown.look.change(hovered, hovered && held, now) {
                self.stale.add(shown.moving(&self.theme, now), self.size);
            }
        }
    }

    /// Draws the controls as they are `now`. Everything else in the frame is up to the app, also what is
    /// behind them.
    ///
    /// In a frame for one part of the window it leaves out what is not in it.
    pub fn draw(&self, frame: &Frame, now: Instant) -> Result<()> {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        let part = frame.part().map(|edges| {
            let [left, top, right, bottom] = edges.map(|edge| edge as f32 / scale(target));
            Area {
                left,
                top,
                right,
                bottom,
            }
        });
        let is_in = |area: Area| part.is_none_or(|part| part.touches(area));
        let card_reach = reach(&self.theme.card_shadows).max(1.0);
        for card in &self.cards {
            let scroll = card.inside.map(|at| &self.scrolls[at]);
            let area = card.area.up(scroll.map_or(0.0, |scroll| scroll.up));
            if !is_in(area.grown(card_reach)) {
                continue;
            }
            let window = scroll.map(|scroll| scroll.window);
            within(window, area, target, || self.draw_card(area, target))?;
        }
        let (theme, shadows) = (&self.theme, &self.shadows);
        let canvas = Canvas {
            target,
            theme,
            shadows,
            now,
            window: self.size,
            opacity: 1.0,
        };
        let pale = |enabled| match &self.off {
            _ if enabled => canvas,
            Some(theme) => Canvas { theme, ..canvas },
            None => Canvas {
                opacity: PALE,
                ..canvas
            },
        };
        let focus = self.focus_at().filter(|_| self.focus_shown && self.active);
        for track in self.tracks.iter().filter(|track| !track.choices.is_empty()) {
            if !is_in(self.around_track(track)) {
                continue;
            }
            let area = sharp(track.area, target);
            let choices = self.shown[track.choices.clone()].iter();
            let choices: Vec<_> = choices.map(|shown| sharp(shown.area, target)).collect();
            let focused = focus.is_some_and(|focus| track.choices.contains(&focus));
            let window = track.home.inside.map(|at| self.scrolls[at].window);
            within(window, track.area, target, || {
                track.draw(area, &choices, focused, &pale(track.enabled))
            })?;
        }
        for (at, shown) in self.shown.iter().enumerate() {
            if !is_in(shown.around(theme)) {
                continue;
            }
            let focused = focus == Some(at);
            let (area, look) = (sharp(shown.area, target), &shown.look);
            let canvas = pale(shown.control.is_enabled());
            within(shown.window, shown.area, target, || match &shown.control {
                Control::Button(button) => {
                    if button.main {
                        canvas.cast(area, theme.button_radius, &canvas.theme.main_shadows)?;
                    }
                    shown.draw_button((button.main, false), area, focused, &canvas)
                }
                Control::Menu(_) => shown.draw_button((false, true), area, focused, &canvas),
                Control::Switch(_) => switch::draw(area, look, focused, &canvas),
                Control::Checkbox(_) => checkbox::draw(area, &shown.text, look, focused, &canvas),
                Control::Choice(_) => picker::draw_choice(area, &shown.text, look, &canvas),
                Control::Slider(_) => slider::draw(area, &shown.text, look, focused, &canvas),
                Control::Progress(_) => {
                    let endless = shown.is_endless().then_some(self.going.0);
                    progress::draw(area, look, endless, &canvas)
                }
                Control::Field(field) => {
                    let active = (self.active || self.typing) && !field.kind.disabled;
                    let focused = active && self.focus_at() == Some(at);
                    field::draw(area, focused, &canvas)?;
                    match &shown.text.icon {
                        Some(icon) => {
                            let can_clear = look.filled && !field.kind.disabled;
                            field::draw_search(area, icon, look, can_clear, &canvas)
                        }
                        None => Ok(()),
                    }
                }
                Control::Label(label) => shown.draw_label(label, target, theme),
                Control::Picture(picture) => picture.draw(shown.area, target),
                Control::Rows(rows) => {
                    let hot = self.hot.filter(|(list, _)| *list == shown.number);
                    let seen = shown
                        .window
                        .map_or(shown.area, |window| shown.area.both(window));
                    let hot = hot.map(|(_, row)| row);
                    rows.draw((shown.area, seen), hot, focused, &canvas)
                }
            })?;
        }
        for (at, scroll) in self.scrolls.iter().enumerate() {
            if let Some(thumb) = scroll.thumb().filter(|thumb| is_in(thumb.grown(1.0))) {
                let lit = self.lit_bar == Some(at);
                within(Some(scroll.window), thumb, target, || {
                    scroll.draw(thumb, lit, &canvas)
                })?;
            }
        }
        if let Some(tip) = &self.tip
            && let Some(shown) = self.shown.iter().find(|shown| shown.number == tip.number)
        {
            tip.draw(shown.area, &canvas)?;
        }
        self.stale.drawn(part, self.size);
        // What still moves is out of date by the next frame.
        if self.tip.as_ref().is_some_and(|tip| tip.is_moving(now)) {
            self.touch_tip();
        }
        for shown in self.shown.iter().filter(|shown| shown.look.is_moving(now)) {
            self.touch(shown.moving(theme, now));
        }
        for track in self.tracks.iter().filter(|track| track.is_moving(now)) {
            self.touch(self.around_track(track));
        }
        for scroll in self.scrolls.iter().filter(|scroll| scroll.is_moving()) {
            self.touch(scroll.window);
        }
        Ok(())
    }

    fn draw_card(&self, area: Area, target: &ID2D1DCRenderTarget) -> Result<()> {
        let theme = &self.theme;
        let shape = D2D1_ROUNDED_RECT {
            rect: sharp(area, target),
            radiusX: theme.card_radius,
            radiusY: theme.card_radius,
        };
        for shadow in &theme.card_shadows {
            let radius = theme.card_radius;
            self.shadows.draw(target, shape.rect, radius, *shadow)?;
        }
        // SAFETY: the shapes and the colours outlive the calls, and the frame is open.
        unsafe {
            let brush = target.CreateSolidColorBrush(&theme.card.d2d(), None)?;
            target.FillRoundedRectangle(&shape, &brush);
            if theme.card_shine.alpha > 0.0 {
                brush.SetColor(&theme.card_shine.d2d());
                target.FillRoundedRectangle(&shape, &brush);
                brush.SetColor(&theme.card.d2d());
                let mut below = shape;
                below.rect.top += 1.0;
                target.FillRoundedRectangle(&below, &brush);
            }
            draw_border(&shape, theme, &brush, target);
        }
        Ok(())
    }
}

impl Look {
    fn new(on: f32) -> Self {
        Self {
            hovered: false,
            pressed: false,
            filled: false,
            hover: Motion::new(0.0),
            press: Motion::new(0.0),
            on: Motion::new(on),
            behind: Motion::new(on),
        }
    }

    /// Returns whether anything is new. The mouse sends far more messages than that.
    fn change(&mut self, hovered: bool, pressed: bool, now: Instant) -> bool {
        if self.hovered == hovered && self.pressed == pressed {
            return false;
        }
        if self.hovered != hovered {
            self.hovered = hovered;
            self.hover.ease_to(as_number(hovered), HOVER, now);
        }
        if self.pressed != pressed {
            self.pressed = pressed;
            self.press.swing_to(as_number(pressed), PRESS, now);
        }
        true
    }

    fn is_moving(&self, now: Instant) -> bool {
        [&self.hover, &self.press, &self.on, &self.behind]
            .iter()
            .any(|motion| motion.is_moving(now))
    }
}

impl<Id> Control<Id> {
    /// None for what only tells something.
    pub(crate) fn id(&self) -> Option<&Id> {
        match self {
            Control::Button(button) => Some(&button.id),
            Control::Switch(switch) => Some(&switch.id),
            Control::Checkbox(checkbox) => Some(&checkbox.id),
            Control::Choice(choice) => Some(&choice.id),
            Control::Slider(slider) => Some(&slider.id),
            Control::Field(field) => Some(&field.id),
            Control::Menu(menu) => Some(&menu.id),
            Control::Rows(rows) => Some(&rows.id),
            Control::Label(_) | Control::Picture(_) | Control::Progress(_) => None,
        }
    }

    /// Whether the mouse and the keyboard reach it.
    pub(crate) fn is_enabled(&self) -> bool {
        match self {
            Control::Button(button) => button.enabled,
            Control::Switch(switch) => switch.enabled,
            Control::Checkbox(checkbox) => checkbox.enabled,
            Control::Choice(choice) => choice.enabled,
            Control::Slider(slider) => slider.enabled,
            Control::Field(field) => !field.kind.disabled,
            Control::Menu(menu) => menu.enabled,
            Control::Rows(rows) => rows.rows.count > 0,
            Control::Label(_) | Control::Picture(_) | Control::Progress(_) => false,
        }
    }

    /// Empty for none.
    pub(crate) fn tip(&self) -> &str {
        match self {
            Control::Button(button) => &button.tip,
            _ => "",
        }
    }

    fn as_slider(&self) -> Option<&Slider<Id>> {
        match self {
            Control::Slider(slider) => Some(slider),
            _ => None,
        }
    }

    /// How much of it is on, from 0 to 1.
    fn part(&self) -> f32 {
        as_number(match self {
            Control::Switch(Switch { on, .. }) => *on,
            Control::Checkbox(Checkbox { ticked, .. }) => *ticked,
            Control::Choice(Choice { chosen, .. }) => *chosen,
            Control::Slider(slider) => return slider.part(),
            Control::Progress(progress) => return progress.part(),
            Control::Button(_)
            | Control::Field(_)
            | Control::Label(_)
            | Control::Picture(_)
            | Control::Menu(_)
            | Control::Rows(_) => false,
        })
    }
}

impl<Id> Shown<Id> {
    fn id(&self) -> Option<&Id> {
        self.control.id()
    }

    /// With everything that is drawn around it, as far as it can be seen.
    fn around(&self, theme: &Theme) -> Area {
        let area = self.area;
        let more = match &self.control {
            Control::Button(button) if button.main => reach(&theme.main_shadows),
            Control::Switch(_) => reach(&theme.knob_shadows),
            Control::Slider(_) => slider::reach(&self.text, theme),
            _ => 0.0,
        };
        // A press makes it smaller, and then for a moment a bit larger.
        let larger = SQUEEZE / 2.0 * (area.right - area.left).max(area.bottom - area.top);
        let around = area.grown(more.max(RING) + larger);
        match self.window {
            Some(window) => around.both(window),
            None => around,
        }
    }

    /// The part that looks different in the next frame when the control moves.
    fn moving(&self, theme: &Theme, now: Instant) -> Area {
        let around = self.around(theme);
        match &self.control {
            // It is wide, and most of the time only its knob gets larger.
            Control::Slider(_) if !self.look.on.is_moving(now) => {
                let knob = slider::knob(self.area, self.look.on.value(now));
                knob.grown(slider::reach(&self.text, theme)).both(around)
            }
            Control::Field(_) => field::clear_area(self.area).both(around),
            _ => around,
        }
    }

    fn is_endless(&self) -> bool {
        matches!(&self.control, Control::Progress(progress) if progress.is_endless())
    }

    fn is_at(&self, mouse: (f32, f32)) -> bool {
        self.area.contains(mouse) && self.window.is_none_or(|window| window.contains(mouse))
    }

    /// How large it wants to be when it can be as wide as `room`. The width is a whole number, so the left
    /// edge of the next one is sharp too.
    fn measure(&mut self, room: f32, theme: &Theme) -> (f32, f32) {
        match &self.control {
            Control::Button(button) if button.no_text => (theme.button_height, theme.button_height),
            Control::Button(button) => {
                let icon = button.icon.map_or(0.0, |_| icon::SIZE + icon::GAP);
                let width = self.text.metrics().width.ceil() + 2.0 * SIDE + icon;
                (width, theme.button_height)
            }
            Control::Menu(_) => {
                let width = self.text.metrics().width.ceil() + 2.0 * SIDE + menu::MORE;
                (width, theme.button_height)
            }
            Control::Choice(_) => {
                let width = self.text.metrics().width.ceil() + 2.0 * picker::SIDE;
                (width, theme.button_height - 2.0 * picker::GAP)
            }
            Control::Switch(_) => switch::SIZE,
            Control::Slider(_) => (slider::SMALLEST, slider::HEIGHT),
            Control::Progress(_) => (slider::SMALLEST, progress::HEIGHT),
            // the list says how large it is
            Control::Rows(_) => (0.0, 0.0),
            Control::Field(field) => {
                let more = f32::from(field.kind.lines - 1);
                let line = self.text.measure(room, true).1;
                (slider::SMALLEST, theme.button_height + more * line)
            }
            Control::Checkbox(_) => {
                let (width, height) = self.text.measure(room - checkbox::TEXT, false);
                (width + checkbox::TEXT, height.max(checkbox::HEIGHT))
            }
            Control::Label(label) => self.text.measure(room, label.one_line),
            Control::Picture(picture) => picture.size,
        }
    }

    fn draw_label(&self, label: &Label, target: &ID2D1DCRenderTarget, theme: &Theme) -> Result<()> {
        let ink = if label.quiet {
            theme.quiet
        } else {
            theme.on_window
        };
        let from = Vector2::new(self.area.left, self.area.top);
        // SAFETY: the colour and the text outlive the calls, and the frame is open.
        unsafe {
            let brush = target.CreateSolidColorBrush(&ink.d2d(), None)?;
            target.DrawTextLayout(
                from,
                self.text.as_interface::<IDWriteTextLayout>(),
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        }
        Ok(())
    }

    fn draw_button(
        &self,
        (main, arrow): (bool, bool),
        area: D2D_RECT_F,
        focused: bool,
        canvas: &Canvas,
    ) -> Result<()> {
        let Canvas {
            target, theme, now, ..
        } = *canvas;
        let text = &self.text;
        let (fill, ink) = if main {
            (theme.accent, theme.on_accent)
        } else {
            (theme.fill, theme.on_fill)
        };
        let (fill_hover, ink_hover) = if main {
            (theme.accent_hover, theme.on_accent_hover)
        } else {
            (theme.fill_hover, theme.on_fill_hover)
        };
        let hover = self.look.hover.value(now);
        let (fill, ink) = (fill.mix(fill_hover, hover), ink.mix(ink_hover, hover));
        let shape = D2D1_ROUNDED_RECT {
            rect: area,
            radiusX: theme.button_radius,
            radiusY: theme.button_radius,
        };
        let middle = Vector2::new(
            (area.left + area.right) / 2.0,
            (area.top + area.bottom) / 2.0,
        );
        let icon = text.icon.as_ref().map(|icon| {
            let size = icon.metrics();
            let alone = matches!(&self.control, Control::Button(button) if button.no_text);
            let left = if alone {
                middle.x - size.width / 2.0
            } else {
                area.left + SIDE
            };
            (icon, Vector2::new(left, middle.y - size.height / 2.0))
        });
        let left = area.left + SIDE + icon.as_ref().map_or(0.0, |_| icon::SIZE + icon::GAP);
        let from = Vector2::new(left, middle.y - text.metrics().height / 2.0);
        let size = 1.0 - SQUEEZE * self.look.press.value(now);
        // SAFETY: the shape, the colours and the text outlive the calls, and the frame is open.
        unsafe {
            let mut before = Matrix3x2::default();
            target.GetTransform(&mut before);
            target.SetTransform(&(Matrix3x2::scale_around(size, size, middle) * before));
            let brush = target.CreateSolidColorBrush(&fill.d2d(), None)?;
            brush.SetOpacity(canvas.opacity);
            target.FillRoundedRectangle(&shape, &brush);
            draw_border(&shape, theme, &brush, target);
            brush.SetColor(&ink.d2d());
            target.DrawTextLayout(
                from,
                text.as_interface::<IDWriteTextLayout>(),
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
            if let Some((icon, from)) = icon {
                target.DrawTextLayout(
                    from,
                    icon.as_interface::<IDWriteTextLayout>(),
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            let arrow = if arrow {
                menu::draw_arrow(area, SIDE, self.look.on.value(now), &brush, target)
            } else {
                Ok(())
            };
            if focused {
                draw_focus(&shape, theme, &brush, target);
            }
            target.SetTransform(&before);
            arrow
        }
    }
}

/// All that decides how a text is laid out, next to the font.
#[derive(PartialEq)]
struct Writing<'a> {
    text: &'a str,
    size: f32,
    weight: u16,
    one_line: bool,
    /// How far apart the lines are.
    spacing: LineSpacing,
    icon: Option<Icon>,
}

fn writing<'a, Id>(control: &'a Control<Id>, theme: &Theme) -> Writing<'a> {
    let ordinary = |text, weight| Writing {
        text,
        size: theme.font_size,
        weight,
        one_line: true,
        spacing: LineSpacing::Default,
        icon: None,
    };
    let lines = LineSpacing::Proportional(LINES);
    match control {
        Control::Button(button) => Writing {
            icon: button.icon,
            ..ordinary(
                if button.no_text { "" } else { &button.text },
                if button.main { 600 } else { 500 },
            )
        },
        Control::Choice(choice) => ordinary(&choice.text, 500),
        Control::Menu(menu) => ordinary(menu.text(), 500),
        Control::Slider(slider) => ordinary(&slider.text, 600),
        Control::Switch(_) | Control::Progress(_) | Control::Picture(_) | Control::Rows(_) => {
            ordinary("", 400)
        }
        Control::Field(field) => Writing {
            icon: field.kind.search.then_some(Icon::SEARCH),
            ..ordinary("", 400)
        },
        Control::Checkbox(checkbox) => Writing {
            one_line: false,
            spacing: lines,
            ..ordinary(&checkbox.text, 400)
        },
        Control::Label(label) => {
            let (size, weight, spacing) = if label.title {
                (theme.title_size, 650, LineSpacing::Default)
            } else if label.small {
                (theme.small_size, 400, LineSpacing::Default)
            } else {
                (theme.font_size, 400, lines)
            };
            Writing {
                text: &label.text,
                size,
                weight,
                one_line: label.one_line,
                spacing,
                icon: None,
            }
        }
    }
}

fn lay_out<Id>(control: &Control<Id>, theme: &Theme) -> Text {
    let writing = writing(control, theme);
    let format = TextFormat::new(&theme.font, writing.size)
        .with_weight(FontWeight(writing.weight))
        .with_line_spacing(writing.spacing);
    if writing.one_line {
        let format = format
            .with_word_wrapping(WordWrapping::NoWrap)
            .with_trimming(Trimming::Character);
        let text: Vec<_> = writing.text.lines().collect();
        let mut text = Text::new(TextLayout::new(
            &text.join(" "),
            &format,
            ONE_LINE,
            ONE_LINE,
        ));
        text.icon = writing.icon.map(|Icon(glyph)| {
            let format = TextFormat::new(&theme.icon_font, icon::SIZE);
            TextLayout::new(&glyph.to_string(), &format, ONE_LINE, ONE_LINE)
        });
        return text;
    }
    Text::new(TextLayout::new(writing.text, &format, ONE_LINE, ONE_LINE))
}

/// Draws something at `area` that can only be seen in `window`.
fn within(
    window: Option<Area>,
    area: Area,
    target: &ID2D1DCRenderTarget,
    draw: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let Some(window) = window else {
        return draw();
    };
    if window.top >= window.bottom
        || area.top - REACH >= window.bottom
        || area.bottom + REACH <= window.top
    {
        return Ok(());
    }
    // SAFETY: the clip outlives the call, and it is taken back.
    unsafe {
        target.PushAxisAlignedClip(&sharp(window, target), D2D1_ANTIALIAS_MODE_ALIASED);
        let done = draw();
        target.PopAxisAlignedClip();
        done
    }
}

/// Moves the edges to the nearest pixels, or a straight edge would be blurred.
pub(crate) fn sharp(area: Area, target: &ID2D1DCRenderTarget) -> D2D_RECT_F {
    let scale = scale(target);
    let edge = |place: f32| (place * scale).round() / scale;
    D2D_RECT_F {
        left: edge(area.left),
        top: edge(area.top),
        right: edge(area.right),
        bottom: edge(area.bottom),
    }
}

/// The line around the control that the keyboard is on.
pub(crate) fn draw_focus(
    shape: &D2D1_ROUNDED_RECT,
    theme: &Theme,
    brush: &ID2D1SolidColorBrush,
    target: &ID2D1DCRenderTarget,
) {
    let around = grown(shape, FOCUS_GAP + FOCUS_WIDTH / 2.0);
    // SAFETY: the shape and the colour outlive the calls, and the frame is open.
    unsafe {
        brush.SetColor(&theme.focus.d2d());
        target.DrawRoundedRectangle(&around, brush, FOCUS_WIDTH, None);
    }
}

/// On the inside of the shape.
pub(crate) fn draw_border(
    shape: &D2D1_ROUNDED_RECT,
    theme: &Theme,
    brush: &ID2D1SolidColorBrush,
    target: &ID2D1DCRenderTarget,
) {
    if theme.border.alpha > 0.0 {
        let edge = grown(shape, -BORDER / 2.0);
        // SAFETY: the shape and the colour outlive the calls, and the frame is open.
        unsafe {
            brush.SetColor(&theme.border.d2d());
            target.DrawRoundedRectangle(&edge, brush, BORDER, None);
        }
    }
}

/// The same shape, `out` larger on every side.
pub(crate) fn grown(shape: &D2D1_ROUNDED_RECT, out: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: shape.rect.left - out,
            top: shape.rect.top - out,
            right: shape.rect.right + out,
            bottom: shape.rect.bottom + out,
        },
        radiusX: shape.radiusX + out,
        radiusY: shape.radiusY + out,
    }
}

fn as_number(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}
