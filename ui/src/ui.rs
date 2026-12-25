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

use crate::{Button, Theme};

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

/// The controls of one window.
///
/// Tell it what the mouse does, and it tells you which button was clicked. It has no timer: ask
/// [`needs_frame`](Self::needs_frame) when to draw again.
///
/// Places are in units of 1/96 inch from the top left corner of the window. Laying out text panics when
/// DirectWrite fails.
pub struct Ui<Id> {
    theme: Theme,
    shown: Vec<Shown<Id>>,
    /// None when it is not over the window.
    mouse: Option<(f32, f32)>,
    /// The mouse button went down on this one, and did not come up yet.
    held: Option<Id>,
    needs_frame: Cell<bool>,
}

/// A button with its place.
struct Shown<Id> {
    button: Button<Id>,
    text: TextLayout,
    area: D2D_RECT_F,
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
            shown: Vec::new(),
            mouse: None,
            held: None,
            needs_frame: Cell::new(true),
        }
    }

    /// Says which buttons there are from now on. Call it again when something changes.
    ///
    /// A button with an `id` that was there before goes on with what it was doing.
    pub fn show(&mut self, buttons: impl IntoIterator<Item = Button<Id>>, now: Instant) {
        let before = std::mem::take(&mut self.shown);
        let shown = buttons.into_iter().map(|button| {
            let old = before.iter().find(|old| old.button.id == button.id);
            let look = old.map_or(Look::new(), |old| old.look);
            place(button, &self.theme, look)
        });
        self.shown = shown.collect();
        self.needs_frame.set(true);
        // One that went away can't be clicked when it comes back.
        let held = self.held.take();
        self.held = held.filter(|id| self.shown.iter().any(|shown| shown.button.id == *id));
        self.follow_mouse(now);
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
        // the last one is drawn on top
        self.shown.iter().rev().find(|shown| shown.contains(mouse))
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
            shown.draw(target, &self.theme, now)?;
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
    fn contains(&self, (x, y): (f32, f32)) -> bool {
        let area = &self.area;
        (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
    }

    fn draw(&self, target: &ID2D1DCRenderTarget, theme: &Theme, now: Instant) -> Result<()> {
        let Self { text, area, .. } = self;
        let (fill, hover, ink) = if self.button.main {
            (theme.accent, theme.accent_hover, theme.on_accent)
        } else {
            (theme.fill, theme.fill_hover, theme.text)
        };
        let fill = fill.mix(hover, self.look.hover.value(now));
        let shape = D2D1_ROUNDED_RECT {
            rect: *area,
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
            brush.SetColor(&ink.d2d());
            target.DrawTextLayout(
                from,
                text.as_interface::<IDWriteTextLayout>(),
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
            target.SetTransform(&before);
        }
        Ok(())
    }
}

fn place<Id>(button: Button<Id>, theme: &Theme, look: Look) -> Shown<Id> {
    let weight = FontWeight(if button.main { 600 } else { 500 });
    let format = TextFormat::new(&theme.font, theme.font_size)
        .with_weight(weight)
        .with_word_wrapping(WordWrapping::NoWrap);
    let text = TextLayout::new(&button.text, &format, ONE_LINE, ONE_LINE);
    let (left, top) = button.at;
    let area = D2D_RECT_F {
        left,
        top,
        right: left + text.metrics().width + 2.0 * SIDE,
        bottom: top + theme.button_height,
    };
    Shown {
        button,
        text,
        area,
        look,
    }
}

fn as_number(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}
