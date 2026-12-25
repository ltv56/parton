use std::cell::Cell;
use std::time::{Duration, Instant};

use parton::{Frame, Motion, Spring, animations_enabled};
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ROUNDED_RECT, ID2D1DCRenderTarget,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows::core::Result;
use windows_text::{FontWeight, TextFormat, TextLayout, WordWrapping};

use crate::accessibility::{CLICK, FOCUS};
use crate::layout::Layout;
use crate::{Area, Button, Item, Theme};

const SIDE: f32 = 15.0;
/// Wider than any screen, so the text of a button stays on one line.
const ONE_LINE: f32 = 100_000.0;
const HOVER: Duration = Duration::from_millis(150);
/// How much smaller a button gets while it is held down.
const SQUEEZE: f32 = 0.06;
/// Goes past the target once, just enough to see.
const PRESS: Spring = Spring {
    stiffness: 420.0,
    damping: 25.0,
};

/// How fast a button goes down when a key presses it. With `PRESS` it gets about as small as with the mouse.
const TAP: f32 = 40.0;
const BORDER: f32 = 1.0;
const FOCUS_GAP: f32 = 2.0;
const FOCUS_WIDTH: f32 = 2.0;

/// The controls of one window.
///
/// Tell it what the mouse and the keyboard do, and it tells you which button was clicked. It has no timer: ask
/// [`needs_frame`](Self::needs_frame) when to draw again.
///
/// Places are in units of 1/96 inch from the top left corner of the window. Laying out text panics when
/// DirectWrite fails.
pub struct Ui<Id> {
    theme: Theme,
    layout: Option<Layout>,
    /// The size of the window.
    size: (f32, f32),
    shown: Vec<Shown<Id>>,
    /// None when it is not over the window.
    mouse: Option<(f32, f32)>,
    /// The mouse button went down on this one, and did not come up yet.
    held: Option<Id>,
    /// Where the keyboard is.
    focus: Option<Id>,
    /// Only after the user touched the keyboard: with the mouse, the ring is in the way.
    focus_shown: bool,
    needs_frame: Cell<bool>,
    /// Goes up when there is something new to tell a screen reader.
    version: u64,
    /// The number for the next button that was not there before.
    next: usize,
}

/// A button with its place.
struct Shown<Id> {
    button: Button<Id>,
    /// Stands for the `id` outside of the app, and is not used again.
    number: usize,
    text: TextLayout,
    area: Area,
    look: Look,
}

/// What the mouse does to a button.
#[derive(Clone, Copy)]
struct Look {
    hovered: bool,
    pressed: bool,
    /// From 0 to 1.
    hover: Motion,
    /// From 0 to 1, and a bit past them.
    press: Motion,
}

impl<Id: Clone + PartialEq> Ui<Id> {
    pub fn new(theme: Theme) -> Self {
        Self {
            theme,
            layout: None,
            size: (0.0, 0.0),
            shown: Vec::new(),
            mouse: None,
            held: None,
            focus: None,
            focus_shown: false,
            needs_frame: Cell::new(true),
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
            shown.text = lay_out(&shown.button, &theme);
        }
        self.theme = theme;
        if let Some(layout) = &mut self.layout {
            layout.measure_again();
        }
        self.place(now);
    }

    /// The width and the height of what the window shows, in units of 1/96 inch. For `WM_SIZE` and
    /// `WM_DPICHANGED`, and before the first frame.
    pub fn set_size(&mut self, size: (f32, f32), now: Instant) {
        if self.size != size {
            self.size = size;
            self.place(now);
        }
    }

    /// Where a control is. None when it is not shown.
    pub fn area(&self, id: &Id) -> Option<Area> {
        let shown = self.shown.iter().find(|shown| shown.button.id == *id);
        shown.map(|shown| shown.area)
    }

    /// Finds the place for everything, and draws it there.
    fn place(&mut self, now: Instant) {
        let Some(layout) = &mut self.layout else {
            return;
        };
        let (shown, height) = (&self.shown, self.theme.button_height);
        // Whole numbers, so the left edge of the next one is sharp too.
        let measure = |at: usize| (shown[at].text.metrics().width.ceil() + 2.0 * SIDE, height);
        let places = layout.places(self.size, measure);
        for (shown, area) in self.shown.iter_mut().zip(places) {
            shown.area = area;
        }
        self.changed();
        self.follow_mouse(now);
    }

    /// Says what there is from now on. Call it again when something changes.
    ///
    /// A button with an `id` that was there before goes on with what it was doing.
    pub fn show(&mut self, content: impl Into<Item<Id>>, now: Instant) {
        let before = std::mem::take(&mut self.shown);
        let (layout, buttons) = Layout::new(content.into());
        let shown = buttons.into_iter().map(|button| {
            let old = before.iter().find(|old| old.button.id == button.id);
            let (number, look) = old.map_or((self.next, Look::new()), |old| (old.number, old.look));
            if old.is_none() {
                self.next += 1;
            }
            Shown {
                text: lay_out(&button, &self.theme),
                button,
                number,
                area: Area::default(),
                look,
            }
        });
        self.shown = shown.collect();
        self.layout = Some(layout);
        // One that went away can't be clicked when it comes back.
        self.held = self.held.take().filter(|id| self.has(id));
        self.focus = self.focus.take().filter(|id| self.has(id));
        self.place(now);
    }

    /// For `WM_MOUSEMOVE`, and with None for `WM_MOUSELEAVE`.
    pub fn mouse_moved(&mut self, to: Option<(f32, f32)>, now: Instant) {
        self.mouse = to;
        self.follow_mouse(now);
    }

    /// For `WM_LBUTTONDOWN`. True when it is on a button. Call `SetCapture` then, to hear of it when
    /// the mouse button comes up outside the window.
    pub fn mouse_down(&mut self, at: (f32, f32), now: Instant) -> bool {
        self.mouse = Some(at);
        self.held = self.under_mouse().map(|shown| shown.button.id.clone());
        if self.held.is_some() {
            self.set_focus(self.held.clone(), false);
        }
        self.follow_mouse(now);
        self.held.is_some()
    }

    /// For `WM_LBUTTONUP`. Returns the button that was clicked: the mouse went down and came up on it.
    pub fn mouse_up(&mut self, at: (f32, f32), now: Instant) -> Option<Id> {
        self.mouse = Some(at);
        let held = self.held.take();
        let over = self.under_mouse().map(|shown| &shown.button.id);
        let clicked = held.filter(|held| over == Some(held));
        self.follow_mouse(now);
        clicked
    }

    /// For `WM_CAPTURECHANGED`: something else took the mouse, so nothing gets clicked. Call it after
    /// [`mouse_up`](Self::mouse_up) too if you like, it does nothing then.
    pub fn mouse_lost(&mut self, now: Instant) {
        self.held = None;
        self.follow_mouse(now);
    }

    /// For the Tab key, `back` when Shift is down. Goes to the next button, in the order of
    /// [`show`](Self::show), and from the last one to the first.
    pub fn focus_next(&mut self, back: bool) {
        let count = self.shown.len();
        if count == 0 {
            return;
        }
        let focus = self.focus.as_ref();
        let at = focus.and_then(|id| self.shown.iter().position(|shown| shown.button.id == *id));
        let next = match (at, back) {
            (Some(at), false) => (at + 1) % count,
            (Some(at), true) => (at + count - 1) % count,
            (None, false) => 0,
            (None, true) => count - 1,
        };
        self.set_focus(Some(self.shown[next].button.id.clone()), true);
    }

    /// For the Enter and the Space key. Returns the button that has the focus. One that is held with the
    /// mouse is not clicked twice.
    pub fn press_focused(&mut self, now: Instant) -> Option<Id> {
        let id = self.focus.clone().filter(|_| self.held.is_none())?;
        self.set_focus(Some(id.clone()), true);
        if animations_enabled()
            && let Some(shown) = self.shown.iter_mut().find(|shown| shown.button.id == id)
        {
            shown.look.press.kick(TAP, PRESS, now);
        }
        self.needs_frame.set(true);
        Some(id)
    }

    /// For the message that you gave to [`Accessibility`](crate::Accessibility), with its `wparam` and
    /// `lparam`. Returns the button that a screen reader clicked.
    pub fn asked(&mut self, wparam: usize, lparam: isize, now: Instant) -> Option<Id> {
        // Any program can send the message, so there may be no such button.
        let shown = self.shown.iter().find(|shown| shown.number == wparam)?;
        let id = shown.button.id.clone();
        match lparam {
            CLICK => {
                self.set_focus(Some(id), true);
                self.press_focused(now)
            }
            FOCUS => {
                self.set_focus(Some(id), true);
                None
            }
            _ => None,
        }
    }

    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    /// The number, the text and the place of each button.
    pub(crate) fn outline(&self) -> impl Iterator<Item = (usize, &str, Area)> {
        let shown = self.shown.iter();
        shown.map(|shown| (shown.number, shown.button.text.as_str(), shown.area))
    }

    pub(crate) fn focused(&self) -> Option<usize> {
        let mut shown = self.shown.iter();
        let id = self.focus.as_ref()?;
        shown
            .find(|shown| shown.button.id == *id)
            .map(|shown| shown.number)
    }

    fn changed(&mut self) {
        self.version += 1;
        self.needs_frame.set(true);
    }

    fn has(&self, id: &Id) -> bool {
        self.shown.iter().any(|shown| shown.button.id == *id)
    }

    fn set_focus(&mut self, focus: Option<Id>, shown: bool) {
        if self.focus != focus || self.focus_shown != shown {
            self.focus = focus;
            self.focus_shown = shown;
            self.changed();
        }
    }

    /// Whether the last frame is out of date, or something in it was still moving. Ask it after your
    /// messages, and wait for a [`FrameTimer`](parton::FrameTimer) before you draw. Most messages of the
    /// mouse change nothing, so don't draw for each of them.
    ///
    /// It stays true until you draw. So don't wait for frames while the window is hidden or minimized.
    pub fn needs_frame(&self) -> bool {
        self.needs_frame.get()
    }

    fn under_mouse(&self) -> Option<&Shown<Id>> {
        let mouse = self.mouse?;
        self.shown.iter().find(|shown| shown.area.contains(mouse))
    }

    /// Sends every button to where it should be, now that something about the mouse changed.
    fn follow_mouse(&mut self, now: Instant) {
        let over = self.under_mouse().map(|shown| shown.button.id.clone());
        for shown in &mut self.shown {
            let id = Some(&shown.button.id);
            let held = self.held.as_ref() == id;
            // While one is held, the others do not light up.
            let hovered = over.as_ref() == id && (held || self.held.is_none());
            if shown.look.change(hovered, hovered && held, now) {
                self.needs_frame.set(true);
            }
        }
    }

    /// Draws the controls as they are `now`. Everything else in the frame is up to the app, also what is
    /// behind them.
    pub fn draw(&self, frame: &Frame, now: Instant) -> Result<()> {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        for shown in &self.shown {
            let focused = self.focus_shown && self.focus.as_ref() == Some(&shown.button.id);
            shown.draw(target, &self.theme, focused, now)?;
        }
        let moving = self.shown.iter().any(|shown| shown.look.is_moving(now));
        self.needs_frame.set(moving);
        Ok(())
    }
}

impl Look {
    fn new() -> Self {
        Self {
            hovered: false,
            pressed: false,
            hover: Motion::new(0.0),
            press: Motion::new(0.0),
        }
    }

    /// Returns whether anything is new. The mouse sends far more messages than that.
    fn change(&mut self, hovered: bool, pressed: bool, now: Instant) -> bool {
        if self.hovered == hovered && self.pressed == pressed {
            return false;
        }
        let animated = animations_enabled();
        if self.hovered != hovered {
            self.hovered = hovered;
            let duration = if animated { HOVER } else { Duration::ZERO };
            self.hover.ease_to(as_number(hovered), duration, now);
        }
        if self.pressed != pressed {
            self.pressed = pressed;
            if animated {
                self.press.swing_to(as_number(pressed), PRESS, now);
            } else {
                self.press = Motion::new(as_number(pressed));
            }
        }
        true
    }

    fn is_moving(&self, now: Instant) -> bool {
        self.hover.is_moving(now) || self.press.is_moving(now)
    }
}

impl<Id> Shown<Id> {
    fn draw(
        &self,
        target: &ID2D1DCRenderTarget,
        theme: &Theme,
        focused: bool,
        now: Instant,
    ) -> Result<()> {
        let text = &self.text;
        let area = sharp(self.area, target);
        let (fill, ink) = if self.button.main {
            (theme.accent, theme.on_accent)
        } else {
            (theme.fill, theme.on_fill)
        };
        let (fill_hover, ink_hover) = if self.button.main {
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
        let from = Vector2::new(area.left + SIDE, middle.y - text.metrics().height / 2.0);
        let size = 1.0 - SQUEEZE * self.look.press.value(now);
        // SAFETY: the shape, the colours and the text outlive the calls, and the frame is open.
        unsafe {
            let mut before = Matrix3x2::default();
            target.GetTransform(&mut before);
            target.SetTransform(&(Matrix3x2::scale_around(size, size, middle) * before));
            let brush = target.CreateSolidColorBrush(&fill.d2d(), None)?;
            target.FillRoundedRectangle(&shape, &brush);
            if theme.border.alpha > 0.0 {
                brush.SetColor(&theme.border.d2d());
                let edge = grown(&shape, -BORDER / 2.0);
                target.DrawRoundedRectangle(&edge, &brush, BORDER, None);
            }
            brush.SetColor(&ink.d2d());
            target.DrawTextLayout(
                from,
                text.as_interface::<IDWriteTextLayout>(),
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
            if focused {
                brush.SetColor(&theme.focus.d2d());
                let around = grown(&shape, FOCUS_GAP + FOCUS_WIDTH / 2.0);
                target.DrawRoundedRectangle(&around, &brush, FOCUS_WIDTH, None);
            }
            target.SetTransform(&before);
        }
        Ok(())
    }
}

fn lay_out<Id>(button: &Button<Id>, theme: &Theme) -> TextLayout {
    let weight = FontWeight(if button.main { 600 } else { 500 });
    let format = TextFormat::new(&theme.font, theme.font_size)
        .with_weight(weight)
        .with_word_wrapping(WordWrapping::NoWrap);
    TextLayout::new(&button.text, &format, ONE_LINE, ONE_LINE)
}

/// Moves the edges to the nearest pixels, or a straight edge would be blurred.
fn sharp(area: Area, target: &ID2D1DCRenderTarget) -> D2D_RECT_F {
    let (mut dpi, mut same) = (96.0, 96.0);
    // SAFETY: both places outlive the call.
    unsafe { target.GetDpi(&mut dpi, &mut same) };
    let scale = dpi / 96.0;
    let edge = |place: f32| (place * scale).round() / scale;
    D2D_RECT_F {
        left: edge(area.left),
        top: edge(area.top),
        right: edge(area.right),
        bottom: edge(area.bottom),
    }
}

/// The same shape, `out` larger on every side.
fn grown(shape: &D2D1_ROUNDED_RECT, out: f32) -> D2D1_ROUNDED_RECT {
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
