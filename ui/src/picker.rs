use std::ops::Range;
use std::time::Instant;

use parton::Motion;
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows::core::Result;
use windows_text::TextLayout;

use crate::Area;
use crate::flow;
use crate::layout::Place;
use crate::ui::{Canvas, Look, draw_border, draw_focus};

/// Between the choices and the edge.
pub(crate) const GAP: f32 = 3.0;
/// On both sides of the text of a choice.
pub(crate) const SIDE: f32 = 14.0;

/// A few choices next to each other, and one of them is chosen.
///
/// Each choice has an `id` of its own, and the app hears which one was clicked. A click changes nothing by
/// itself: the app says with [`Ui::show`](crate::Ui::show) what is chosen now.
#[derive(Clone, Debug)]
pub struct Picker<Id> {
    pub(crate) name: String,
    pub(crate) chosen: Id,
    pub(crate) choices: Vec<(Id, String)>,
    pub(crate) enabled: bool,
}

/// One of them.
#[derive(PartialEq)]
pub(crate) struct Choice<Id> {
    pub(crate) id: Id,
    pub(crate) text: String,
    pub(crate) chosen: bool,
    pub(crate) enabled: bool,
}

/// What is behind the choices of one picker.
pub(crate) struct Track {
    pub(crate) name: String,
    /// The numbers of its choices among all controls.
    pub(crate) choices: Range<usize>,
    pub(crate) enabled: bool,
    /// None when the app chose something that is not there.
    pub(crate) chosen: Option<usize>,
    /// Stands for it outside of the app, and is not used again.
    pub(crate) number: usize,
    pub(crate) home: Place,
    pub(crate) area: Area,
    /// Where the pill is, 1.5 for the middle between the second and the third choice.
    pub(crate) at: Motion,
    /// The same for the drop behind it.
    pub(crate) behind: Motion,
}

impl<Id> Picker<Id> {
    /// `name` is for screen readers, `chosen` is the `id` of one of the choices.
    pub fn new(name: impl Into<String>, chosen: Id) -> Self {
        Self {
            name: name.into(),
            chosen,
            choices: Vec::new(),
            enabled: true,
        }
    }

    /// False when it can't be used now. It is there, but pale, and neither the mouse nor the keyboard reaches it.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn choice(mut self, id: Id, text: impl Into<String>) -> Self {
        self.choices.push((id, text.into()));
        self
    }
}

impl Track {
    pub(crate) fn is_moving(&self, now: Instant) -> bool {
        self.at.is_moving(now) || self.behind.is_moving(now)
    }

    /// `choices` are the places of its choices.
    pub(crate) fn draw(
        &self,
        area: D2D_RECT_F,
        choices: &[D2D_RECT_F],
        focused: bool,
        canvas: &Canvas,
    ) -> Result<()> {
        let Canvas {
            target, theme, now, ..
        } = *canvas;
        let round = |rect, radius| D2D1_ROUNDED_RECT {
            rect,
            radiusX: radius,
            radiusY: radius,
        };
        let track = round(area, theme.button_radius + GAP);
        // SAFETY: the shapes and the colours outlive the calls, and the frame is open.
        unsafe {
            let brush = target.CreateSolidColorBrush(&theme.fill.d2d(), None)?;
            brush.SetOpacity(canvas.opacity);
            target.FillRoundedRectangle(&track, &brush);
            draw_border(&track, theme, &brush, target);
            if self.chosen.is_some() {
                let pill = pill(self.at.value(now), choices);
                // the shadow is drawn at whole pixels, and moved from there
                let moved = pill.left - area.left;
                let still = D2D_RECT_F {
                    left: area.left,
                    right: pill.right - moved,
                    ..pill
                };
                let mut before = Matrix3x2::default();
                target.GetTransform(&mut before);
                target.SetTransform(&(Matrix3x2::translation(moved, 0.0) * before));
                let drawn = canvas.cast(still, theme.button_radius, &theme.pill_shadows);
                target.SetTransform(&before);
                drawn?;
                brush.SetColor(&theme.pill.d2d());
                let pill = round(pill, theme.button_radius);
                // a pale one would be seen twice
                if theme.flowing && canvas.opacity == 1.0 {
                    let behind = self::pill(self.behind.value(now), choices);
                    flow::fill(&pill, behind, &brush, target)?;
                } else {
                    target.FillRoundedRectangle(&pill, &brush);
                }
            }
            if focused {
                draw_focus(&track, theme, &brush, target);
            }
        }
        Ok(())
    }
}

/// Between two choices it is as wide as something between the two. It never leaves the first or the last
/// one: there it gets narrower instead, as if it was pressed against the edge.
fn pill(at: f32, choices: &[D2D_RECT_F]) -> D2D_RECT_F {
    let last = choices.len() - 1;
    let from = (at.max(0.0) as usize).min(last.saturating_sub(1));
    let to = (from + 1).min(last);
    let (from, to, part) = (choices[from], choices[to], at - from as f32);
    let mix = |from: f32, to: f32| from + (to - from) * part;
    D2D_RECT_F {
        left: mix(from.left, to.left).max(choices[0].left),
        right: mix(from.right, to.right).min(choices[last].right),
        ..from
    }
}

pub(crate) fn draw_choice(
    area: D2D_RECT_F,
    text: &TextLayout,
    look: &Look,
    canvas: &Canvas,
) -> Result<()> {
    let Canvas {
        target, theme, now, ..
    } = *canvas;
    let ink = theme.quiet.mix(theme.on_window, look.hover.value(now));
    let ink = ink.mix(theme.on_pill, look.on.value(now).clamp(0.0, 1.0));
    let middle = (area.top + area.bottom) / 2.0;
    let from = Vector2::new(area.left + SIDE, middle - text.metrics().height / 2.0);
    // SAFETY: the colour and the text outlive the calls, and the frame is open.
    unsafe {
        let brush = target.CreateSolidColorBrush(&ink.d2d(), None)?;
        brush.SetOpacity(canvas.opacity);
        target.DrawTextLayout(
            from,
            text.as_interface::<IDWriteTextLayout>(),
            &brush,
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pill_is_between_two_choices_and_stays_inside() {
        let choice = |left, right| D2D_RECT_F {
            left,
            top: 0.0,
            right,
            bottom: 30.0,
        };
        let choices = [choice(0.0, 40.0), choice(40.0, 100.0), choice(100.0, 120.0)];
        let sides = |at: f32| {
            let pill = pill(at, &choices);
            (pill.left.round(), pill.right.round())
        };
        assert_eq!(sides(0.0), (0.0, 40.0));
        assert_eq!(sides(0.5), (20.0, 70.0));
        assert_eq!(sides(1.0), (40.0, 100.0));
        assert_eq!(sides(2.0), (100.0, 120.0));
        assert_eq!(sides(-0.1), (0.0, 34.0));
        assert_eq!(sides(2.1), (106.0, 120.0));
        let only = pill(0.0, &choices[..1]);
        assert_eq!((only.left, only.right), (0.0, 40.0));
    }
}
