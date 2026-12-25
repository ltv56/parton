use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT;
use windows::core::Result;

use crate::ui::{Canvas, grown};

/// Between the edge and the text.
pub(crate) const SIDE: f32 = 13.0;
const LINE: f32 = 1.0;
const FOCUS_LINE: f32 = 1.5;
/// Around the one that has the keyboard.
const GLOW: f32 = 4.0;

/// Something to write a line of text in.
///
/// This is only its frame and its place. The text is in [`Fields`](crate::Fields), and without that it stays
/// empty.
#[derive(Clone, Debug)]
pub struct Field<Id> {
    pub(crate) id: Id,
    pub(crate) name: String,
    pub(crate) hint: String,
}

impl<Id> Field<Id> {
    /// `id` is how the app knows it from the others, so no two may have the same. `name` is for screen readers:
    /// most often it is the text of the label next to it.
    pub fn new(id: Id, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            hint: String::new(),
        }
    }

    /// Pale words in an empty field, such as "Search". They go away with the first letter, so what the user has
    /// to know belongs into a label.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }
}

pub(crate) fn draw(area: D2D_RECT_F, focused: bool, canvas: &Canvas) -> Result<()> {
    let Canvas { target, theme, .. } = *canvas;
    let shape = D2D1_ROUNDED_RECT {
        rect: area,
        radiusX: theme.button_radius,
        radiusY: theme.button_radius,
    };
    let (line, color) = if focused {
        (FOCUS_LINE, theme.accent)
    } else if theme.border.alpha > 0.0 {
        (LINE, theme.border)
    } else {
        (LINE, theme.on_window.with_alpha(0.13))
    };
    // SAFETY: the shapes and the colours outlive the calls, and the frame is open.
    unsafe {
        let brush = target.CreateSolidColorBrush(&theme.field.d2d(), None)?;
        target.FillRoundedRectangle(&shape, &brush);
        if focused {
            brush.SetColor(&theme.accent.with_alpha(0.24).d2d());
            target.DrawRoundedRectangle(&grown(&shape, GLOW / 2.0), &brush, GLOW, None);
        }
        brush.SetColor(&color.d2d());
        target.DrawRoundedRectangle(&grown(&shape, -line / 2.0), &brush, line, None);
    }
    Ok(())
}
