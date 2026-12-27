use windows::Foundation::Numerics::Vector2;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows::core::Result;
use windows_text::TextLayout;

use crate::ui::{Canvas, Look, grown};
use crate::{Area, icon};

/// Between the edge and the text.
pub(crate) const SIDE: f32 = 13.0;
const LINE: f32 = 1.0;
const FOCUS_LINE: f32 = 1.5;
/// Around the one that has the keyboard.
const GLOW: f32 = 4.0;
/// The room for the × at the right of a search. The mouse can click all of it.
const CLEAR: f32 = 36.0;
/// From the middle of the × to its ends.
const CROSS: f32 = 4.5;
const CROSS_LINE: f32 = 1.3;
/// Between the edge and what lights up behind the ×.
const CLEAR_GAP: f32 = 5.0;

/// Something to write in: one line, or a few with [`Field::lines`].
///
/// This is only its frame and its place. The text is in [`Fields`](crate::Fields), and without that it stays
/// empty.
#[derive(Clone, Debug, PartialEq)]
pub struct Field<Id> {
    pub(crate) id: Id,
    pub(crate) kind: Kind,
}

/// Everything that the edit control has to know.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Kind {
    pub(crate) name: String,
    pub(crate) hint: String,
    pub(crate) password: bool,
    pub(crate) disabled: bool,
    pub(crate) search: bool,
    /// How many can be seen at once. For more than one, the text can have any number.
    pub(crate) lines: u16,
}

impl Kind {
    /// How far the text is from the left and the right edge.
    pub(crate) fn sides(&self) -> (f32, f32) {
        if self.search {
            (SIDE + icon::SIZE + icon::GAP, CLEAR)
        } else {
            (SIDE, SIDE)
        }
    }
}

impl<Id> Field<Id> {
    /// `id` is how the app knows it from the others, so no two may have the same. `name` is for screen readers:
    /// most often it is the text of the label next to it.
    pub fn new(id: Id, name: impl Into<String>) -> Self {
        Self {
            id,
            kind: Kind {
                name: name.into(),
                hint: String::new(),
                password: false,
                disabled: false,
                search: false,
                lines: 1,
            },
        }
    }

    /// Pale words in an empty field, such as "Search". They go away with the first letter, so what the user has
    /// to know belongs into a label.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.kind.hint = hint.into();
        self
    }

    /// Shows dots instead of letters. Screen readers don't say what is written either, and nobody can copy it. To let
    /// the user look at it for a moment, leave it out for that long.
    pub fn password(mut self) -> Self {
        self.kind.password = true;
        self.kind.lines = 1;
        self
    }

    /// With a magnifier before the text. As long as there is a text, an × behind it deletes all of it, and so does the
    /// Esc key. For the app that is the same as when the user does it letter by letter. A search always has one line.
    pub fn search(mut self) -> Self {
        self.kind.search = true;
        self.kind.lines = 1;
        self
    }

    /// With more than one, long lines wrap, Enter starts a new one, and Ctrl+Enter is what Enter is in the others.
    /// So many are seen at once, and the text can have more: then it scrolls. A password always has one line.
    pub fn lines(mut self, lines: u16) -> Self {
        if !self.kind.password && !self.kind.search {
            self.kind.lines = lines.max(1);
        }
        self
    }

    /// One that is off is pale, and neither the mouse nor the keyboard reaches it. Its text stays, and the app can
    /// still change it.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.kind.disabled = !enabled;
        self
    }
}

/// Where the × of a search is.
pub(crate) fn clear_area(area: Area) -> Area {
    Area {
        left: area.right - CLEAR,
        ..area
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
        // Only the line gets pale. The edit control lies on the rest, and it can't be see-through.
        brush.SetOpacity(canvas.opacity);
        target.DrawRoundedRectangle(&grown(&shape, -line / 2.0), &brush, line, None);
    }
    Ok(())
}

/// The magnifier, and the × when the user can delete something.
pub(crate) fn draw_search(
    area: D2D_RECT_F,
    icon: &TextLayout,
    look: &Look,
    can_clear: bool,
    canvas: &Canvas,
) -> Result<()> {
    let Canvas {
        target, theme, now, ..
    } = *canvas;
    let middle = (area.top + area.bottom) / 2.0;
    let from = Vector2::new(area.left + SIDE, middle - icon.metrics().height / 2.0);
    let hover = look.hover.value(now);
    let (radius, x) = (
        (theme.button_radius - CLEAR_GAP).max(3.0),
        area.right - CLEAR / 2.0,
    );
    let half = middle - area.top - CLEAR_GAP;
    let behind = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: x - half,
            top: middle - half,
            right: x + half,
            bottom: middle + half,
        },
        radiusX: radius,
        radiusY: radius,
    };
    let round = D2D1_STROKE_STYLE_PROPERTIES {
        startCap: D2D1_CAP_STYLE_ROUND,
        endCap: D2D1_CAP_STYLE_ROUND,
        ..Default::default()
    };
    // SAFETY: the shapes, the colours and the text outlive the calls, and the frame is open.
    unsafe {
        let brush = target.CreateSolidColorBrush(&theme.quiet.d2d(), None)?;
        brush.SetOpacity(canvas.opacity);
        let icon = icon.as_interface::<IDWriteTextLayout>();
        target.DrawTextLayout(from, icon, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
        if !can_clear {
            return Ok(());
        }
        brush.SetColor(&theme.fill_hover.d2d());
        brush.SetOpacity(canvas.opacity * hover);
        target.FillRoundedRectangle(&behind, &brush);
        brush.SetColor(&theme.quiet.mix(theme.on_fill_hover, hover).d2d());
        brush.SetOpacity(canvas.opacity);
        let round = target.GetFactory()?.CreateStrokeStyle(&round, None)?;
        // a bit smaller while it is held down
        let end = CROSS * (1.0 - 0.15 * look.press.value(now));
        for up in [-end, end] {
            let (from, to) = (
                Vector2::new(x - end, middle + up),
                Vector2::new(x + end, middle - up),
            );
            target.DrawLine(from, to, &brush, CROSS_LINE, &round);
        }
    }
    Ok(())
}
