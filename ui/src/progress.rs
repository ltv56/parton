use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT;
use windows::core::Result;

use crate::ui::{Canvas, Look, draw_border};

pub(crate) const HEIGHT: f32 = 6.0;

/// A line that fills up while something is going on.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub(crate) name: String,
    part: f32,
}

impl Progress {
    /// `part` is how much is done, from 0 to 1. `name` is for screen readers, and says what is going on.
    pub fn new(name: impl Into<String>, part: f32) -> Self {
        Self {
            name: name.into(),
            part,
        }
    }

    pub(crate) fn part(&self) -> f32 {
        // also for something like 0 of 0 bytes
        if self.part.is_nan() {
            return 0.0;
        }
        self.part.clamp(0.0, 1.0)
    }
}

pub(crate) fn draw(area: D2D_RECT_F, look: &Look, canvas: &Canvas) -> Result<()> {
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
        if part > 0.0 {
            brush.SetColor(&theme.accent.d2d());
            let width = (part * (area.right - area.left)).max(2.0 * radius);
            let right = area.left + width;
            target.FillRoundedRectangle(&round(D2D_RECT_F { right, ..area }), &brush);
        }
        draw_border(&round(area), theme, &brush, target);
    }
    Ok(())
}
