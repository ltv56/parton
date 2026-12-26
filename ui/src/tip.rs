use std::time::{Duration, Instant};

use parton::Motion;
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ROUNDED_RECT, ID2D1DCRenderTarget,
    ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows::core::Result;
use windows_text::{TextFormat, TextLayout};

use crate::ui::{Canvas, draw_border, sharp};
use crate::{Area, Theme};

/// How long the mouse has to rest on a control. Windows takes about as long.
const DELAY: Duration = Duration::from_millis(500);
const FADE: Duration = Duration::from_millis(120);
const WIDEST: f32 = 260.0;
const HIGHEST: f32 = 100_000.0;
/// Around the text.
const SIDE: f32 = 10.0;
const TOP: f32 = 6.0;
const RADIUS: f32 = 8.0;
/// Between the control and the tip.
pub(crate) const GAP: f32 = 8.0;
/// Between the tip and the edge of the window.
const EDGE: f32 = 4.0;

/// The one tip that is there or will be.
pub(crate) struct Tip {
    /// The number of its control.
    pub(crate) number: usize,
    text: String,
    state: State,
}

enum State {
    Waits(Instant),
    Shown(TextLayout, Motion),
    /// The user did something, so it is in the way. It stays away until the mouse goes to something else.
    Gone,
}

impl Tip {
    /// `at_once` when there was another one until now: the user reads them one after the other.
    pub(crate) fn new(number: usize, text: &str, at_once: bool, now: Instant) -> Self {
        Self {
            number,
            text: text.into(),
            state: State::Waits(if at_once {
                now.checked_sub(DELAY).unwrap_or(now)
            } else {
                now
            }),
        }
    }

    pub(crate) fn is_for(&self, number: usize, text: &str) -> bool {
        self.number == number && self.text == text
    }

    pub(crate) fn is_shown(&self) -> bool {
        matches!(self.state, State::Shown(..))
    }

    pub(crate) fn is_moving(&self, now: Instant) -> bool {
        matches!(&self.state, State::Shown(_, seen) if seen.is_moving(now))
    }

    pub(crate) fn go(&mut self) {
        self.state = State::Gone;
    }

    /// Returns how long it still waits. When it does not, it is there from now on.
    pub(crate) fn wait(&mut self, theme: &Theme, now: Instant) -> Option<Duration> {
        let State::Waits(since) = self.state else {
            return None;
        };
        let left = DELAY.saturating_sub(now.saturating_duration_since(since));
        if !left.is_zero() {
            return Some(left);
        }
        let format = TextFormat::new(&theme.font, theme.font_size);
        let text = TextLayout::new(&self.text, &format, WIDEST, HIGHEST);
        let mut seen = Motion::new(0.0);
        seen.ease_to(1.0, FADE, now);
        self.state = State::Shown(text, seen);
        None
    }

    /// Where it is, under its control. None when it is not shown.
    pub(crate) fn area(&self, control: Area, window: (f32, f32)) -> Option<Area> {
        match &self.state {
            State::Shown(text, _) => Some(under(control, size(text), window)),
            State::Waits(_) | State::Gone => None,
        }
    }

    pub(crate) fn draw(&self, control: Area, canvas: &Canvas) -> Result<()> {
        let State::Shown(text, seen) = &self.state else {
            return Ok(());
        };
        let area = under(control, size(text), canvas.window);
        draw(area, text, seen.value(canvas.now), canvas)
    }
}

/// With the room around the text.
pub(crate) fn size(text: &TextLayout) -> (f32, f32) {
    let size = text.metrics();
    (
        size.width.ceil() + 2.0 * SIDE,
        size.height.ceil() + 2.0 * TOP,
    )
}

pub(crate) fn draw(area: Area, text: &TextLayout, seen: f32, canvas: &Canvas) -> Result<()> {
    let Canvas { target, theme, .. } = *canvas;
    let area = sharp(area, target);
    let shape = D2D1_ROUNDED_RECT {
        rect: area,
        radiusX: RADIUS,
        radiusY: RADIUS,
    };
    // SAFETY: the shape and the colours outlive the calls, and the frame is open.
    let brush = unsafe { target.CreateSolidColorBrush(&theme.tip.d2d(), None)? };
    // SAFETY: the same.
    unsafe {
        brush.SetOpacity(seen);
        target.FillRoundedRectangle(&shape, &brush);
        draw_border(&shape, theme, &brush, target);
        brush.SetColor(&theme.on_tip.d2d());
    }
    write(area, text, &brush, target);
    Ok(())
}

/// The text of a tip that has this place.
pub(crate) fn write(
    area: D2D_RECT_F,
    text: &TextLayout,
    brush: &ID2D1SolidColorBrush,
    target: &ID2D1DCRenderTarget,
) {
    // SAFETY: the colour and the text outlive the call, and the frame is open.
    unsafe {
        target.DrawTextLayout(
            Vector2::new(area.left + SIDE, area.top + TOP),
            text.as_interface::<IDWriteTextLayout>(),
            brush,
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
        );
    }
}

/// Under the middle of the control, or above it when there is no room.
fn under(control: Area, size: (f32, f32), window: (f32, f32)) -> Area {
    let (under, above) = tops(control, size.1);
    let no_room = under + size.1 + EDGE > window.1 && above >= EDGE;
    place(control, size, window, if no_room { above } else { under })
}

/// Above the middle of the control, or under it when there is no room.
pub(crate) fn above(control: Area, size: (f32, f32), window: (f32, f32)) -> Area {
    let (under, above) = tops(control, size.1);
    place(
        control,
        size,
        window,
        if above >= EDGE { above } else { under },
    )
}

/// The top of a tip that is under the control, and of one that is above it.
fn tops(control: Area, height: f32) -> (f32, f32) {
    (control.bottom + GAP, control.top - GAP - height)
}

/// Never out of the window at the left, where a text starts.
fn place(control: Area, (width, height): (f32, f32), window: (f32, f32), top: f32) -> Area {
    let middle = (control.left + control.right) / 2.0;
    let left = (middle - width / 2.0)
        .min(window.0 - EDGE - width)
        .max(EDGE);
    Area {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tip_stays_in_the_window() {
        let window = (200.0, 100.0);
        let at = |left: f32, top: f32| {
            let control = Area {
                left,
                top,
                right: left + 20.0,
                bottom: top + 20.0,
            };
            let tip = under(control, (60.0, 30.0), window);
            assert_eq!((tip.right - tip.left, tip.bottom - tip.top), (60.0, 30.0));
            (tip.left, tip.top)
        };
        assert_eq!(at(90.0, 10.0), (70.0, 38.0));
        assert_eq!(at(0.0, 10.0), (4.0, 38.0));
        assert_eq!(at(180.0, 10.0), (136.0, 38.0));
        assert_eq!(at(90.0, 60.0), (70.0, 22.0));
        // no room on both sides
        let control = Area {
            left: 0.0,
            top: 20.0,
            right: 300.0,
            bottom: 90.0,
        };
        let tip = under(control, (400.0, 30.0), window);
        assert_eq!((tip.left, tip.top), (4.0, 98.0));
        let tip = above(control, (400.0, 30.0), window);
        assert_eq!((tip.left, tip.top), (4.0, 98.0));
        let control = Area {
            top: 42.0,
            ..control
        };
        assert_eq!(above(control, (60.0, 30.0), window).top, 4.0);
    }
}
