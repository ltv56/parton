use std::time::Duration;

use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT;
use windows::core::Result;

use crate::ui::{Canvas, Look, draw_border};

pub(crate) const HEIGHT: f32 = 6.0;
/// The time between two steps of a line without an end. Every frame of a fast screen would cost far more.
pub(crate) const STEP: Duration = Duration::from_millis(33);
/// How long it takes to go round once.
const ROUND: Duration = Duration::from_millis(2400);
/// How much of the line its piece is.
const PIECE: f32 = 0.35;

/// A line that fills up while something is going on.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub(crate) name: String,
    /// None when nobody knows.
    part: Option<f32>,
}

impl Progress {
    /// `part` is how much is done, from 0 to 1. `name` is for screen readers, and says what is going on.
    pub fn new(name: impl Into<String>, part: f32) -> Self {
        Self {
            name: name.into(),
            part: Some(part),
        }
    }

    /// For when nobody knows how long it takes: a piece goes along the line until you show something else.
    ///
    /// It moves as long as it can be seen, so take it away when the work is done. It stands still when animations are
    /// off in Windows.
    pub fn endless(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            part: None,
        }
    }

    pub(crate) fn is_endless(&self) -> bool {
        self.part.is_none()
    }

    pub(crate) fn part(&self) -> f32 {
        // also for something like 0 of 0 bytes
        let part = self.part.filter(|part| !part.is_nan());
        part.map_or(0.0, |part| part.clamp(0.0, 1.0))
    }
}

/// Where the piece is after `time`, from 0 to 1. It is cut off at the ends.
fn piece(time: Duration) -> (f32, f32) {
    let round = (time.as_secs_f64() / ROUND.as_secs_f64()).fract() as f32;
    let left = round * (1.0 + PIECE) - PIECE;
    (left.max(0.0), (left + PIECE).min(1.0))
}

/// Where the piece is when it does not move.
pub(crate) fn still() -> Duration {
    ROUND / 2
}

/// `endless` is how long a line without an end has been going.
pub(crate) fn draw(
    area: D2D_RECT_F,
    look: &Look,
    endless: Option<Duration>,
    canvas: &Canvas,
) -> Result<()> {
    let Canvas {
        target, theme, now, ..
    } = *canvas;
    let radius = (area.bottom - area.top) / 2.0;
    let round = |rect| D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };
    let part = look.on.value(now);
    // SAFETY: the shapes and the colours outlive the calls, and the frame is open.
    unsafe {
        let brush = target.CreateSolidColorBrush(&theme.track.d2d(), None)?;
        target.FillRoundedRectangle(&round(area), &brush);
        if let Some(time) = endless {
            brush.SetColor(&theme.accent.d2d());
            let (from, to) = piece(time);
            let width = area.right - area.left;
            let mut piece = round(D2D_RECT_F {
                left: area.left + from * width,
                right: area.left + to * width,
                ..area
            });
            // so it gets thin at the ends
            piece.radiusX = radius.min((to - from) * width / 2.0);
            target.FillRoundedRectangle(&piece, &brush);
        } else if part > 0.0 {
            brush.SetColor(&theme.accent.d2d());
            let width = (part * (area.right - area.left)).max(2.0 * radius);
            let right = area.left + width;
            target.FillRoundedRectangle(&round(D2D_RECT_F { right, ..area }), &brush);
        }
        draw_border(&round(area), theme, &brush, target);
    }
    Ok(())
}
