use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows::core::Result;
use windows_text::TextLayout;

use crate::ui::{Canvas, Look, draw_focus, grown};

/// The side of the box.
const SIDE: f32 = 22.0;
/// The text starts this far from the left edge.
pub(crate) const TEXT: f32 = SIDE + 10.0;
/// High enough to hit it, also without a text.
pub(crate) const HEIGHT: f32 = 24.0;
const RADIUS: f32 = 7.0;
const EDGE: f32 = 1.5;
/// How much smaller the box gets while it is held down.
const SQUEEZE: f32 = 0.15;
/// The three corners of the tick, from the corner of the box.
const TICK: [(f32, f32); 3] = [(6.0, 11.5), (9.4, 14.9), (16.0, 8.0)];
const TICK_WIDTH: f32 = 2.4;

/// A box with a text, that the user can tick.
///
/// A click changes nothing by itself. The app hears of it, and says with [`Ui::show`](crate::Ui::show) what
/// is ticked now.
#[derive(Clone, Debug, PartialEq)]
pub struct Checkbox<Id> {
    pub(crate) id: Id,
    pub(crate) text: String,
    pub(crate) ticked: bool,
    pub(crate) enabled: bool,
}

impl<Id> Checkbox<Id> {
    /// `id` is how the app knows it from the others, so no two may have the same. A click on the text works
    /// too. A long text goes on in the next line.
    pub fn new(id: Id, text: impl Into<String>, ticked: bool) -> Self {
        Self {
            id,
            text: text.into(),
            ticked,
            enabled: true,
        }
    }

    /// False when it can't be used now. It is there, but pale, and neither the mouse nor the keyboard reaches it.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

pub(crate) fn draw(
    area: D2D_RECT_F,
    text: &TextLayout,
    look: &Look,
    focused: bool,
    canvas: &Canvas,
) -> Result<()> {
    let Canvas {
        target, theme, now, ..
    } = *canvas;
    let mix = look.on.value(now).clamp(0.0, 1.0);
    let metrics = text.metrics();
    let line = metrics.height / metrics.line_count.max(1) as f32;
    // The box is next to the first line. Whichever is lower sits in the middle of the other.
    let first = line.max(HEIGHT);
    let top = area.top + ((first - SIDE) / 2.0).round();
    let from = Vector2::new(area.left + TEXT, area.top + (first - line) / 2.0);
    let shape = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: area.left,
            top,
            right: area.left + SIDE,
            bottom: top + SIDE,
        },
        radiusX: RADIUS,
        radiusY: RADIUS,
    };
    let middle = Vector2::new(area.left + SIDE / 2.0, top + SIDE / 2.0);
    let size = 1.0 - SQUEEZE * look.press.value(now);
    // SAFETY: the shapes, the colours and the text outlive the calls, and the frame is open.
    unsafe {
        let brush = target.CreateSolidColorBrush(&theme.on_window.d2d(), None)?;
        brush.SetOpacity(canvas.opacity);
        target.DrawTextLayout(
            from,
            text.as_interface::<IDWriteTextLayout>(),
            &brush,
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
        );
        let round = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            ..Default::default()
        };
        let round = target.GetFactory()?.CreateStrokeStyle(&round, None)?;

        let mut before = Matrix3x2::default();
        target.GetTransform(&mut before);
        target.SetTransform(&(Matrix3x2::scale_around(size, size, middle) * before));
        brush.SetColor(&theme.field.mix(theme.accent, mix).d2d());
        target.FillRoundedRectangle(&shape, &brush);
        // At the end it has the colour of what is under it, and a pale one would be seen twice.
        if mix < 1.0 {
            brush.SetColor(&theme.quiet.mix(theme.accent, mix).d2d());
            target.DrawRoundedRectangle(&grown(&shape, -EDGE / 2.0), &brush, EDGE, None);
        }
        brush.SetColor(&theme.on_accent.d2d());
        let corner = |(x, y): (f32, f32)| Vector2::new(area.left + x, top + y);
        for (start, end) in tick(mix) {
            target.DrawLine(corner(start), corner(end), &brush, TICK_WIDTH, &round);
        }
        if focused {
            draw_focus(&shape, theme, &brush, target);
        }
        target.SetTransform(&before);
    }
    Ok(())
}

type Line = ((f32, f32), (f32, f32));

/// The lines of the tick when `part` of it is drawn, from 0 to 1.
fn tick(part: f32) -> Vec<Line> {
    let length = |(from, to): Line| (to.0 - from.0).hypot(to.1 - from.1);
    let lines = [(TICK[0], TICK[1]), (TICK[1], TICK[2])];
    let mut left = part * lines.into_iter().map(length).sum::<f32>();
    let mut drawn = Vec::new();
    for (from, to) in lines {
        if left <= 0.0 {
            break;
        }
        let part = (left / length((from, to))).min(1.0);
        let at = |from: f32, to: f32| from + (to - from) * part;
        drawn.push((from, (at(from.0, to.0), at(from.1, to.1))));
        left -= length((from, to));
    }
    drawn
}
