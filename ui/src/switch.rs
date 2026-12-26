use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT;
use windows::core::Result;

use crate::flow;
use crate::ui::{Canvas, Look, draw_border, draw_focus};

pub(crate) const SIZE: (f32, f32) = (48.0, 28.0);
/// Between the knob and the edge.
const GAP: f32 = 3.0;
/// How much wider the knob gets while it is held down.
const STRETCH: f32 = 6.0;

/// Something that is on or off, and changes at once.
///
/// A click changes nothing by itself. The app hears of it, and says with [`Ui::show`](crate::Ui::show) what
/// is on now.
#[derive(Clone, Debug, PartialEq)]
pub struct Switch<Id> {
    pub(crate) id: Id,
    pub(crate) name: String,
    pub(crate) on: bool,
    pub(crate) enabled: bool,
}

impl<Id> Switch<Id> {
    /// `id` is how the app knows it from the others, so no two may have the same. `name` is for screen
    /// readers: most often it is the text of the label next to it.
    pub fn new(id: Id, name: impl Into<String>, on: bool) -> Self {
        Self {
            id,
            name: name.into(),
            on,
            enabled: true,
        }
    }

    /// False when it can't be used now. It is there, but pale, and neither the mouse nor the keyboard reaches it.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

pub(crate) fn draw(area: D2D_RECT_F, look: &Look, focused: bool, canvas: &Canvas) -> Result<()> {
    let Canvas {
        target, theme, now, ..
    } = *canvas;
    let round = |rect: D2D_RECT_F| {
        let radius = (rect.bottom - rect.top) / 2.0;
        D2D1_ROUNDED_RECT {
            rect,
            radiusX: radius,
            radiusY: radius,
        }
    };
    let (on, press) = (look.on.value(now), look.press.value(now));
    let mix = on.clamp(0.0, 1.0);
    let track = round(area);
    let size = area.bottom - area.top - 2.0 * GAP;
    let width = size + STRETCH * press;
    let left = area.left + GAP;
    // the shadow is drawn at whole pixels, and moved from there
    let way = area.right - GAP - width - left;
    let moved = on * way;
    let knob = round(D2D_RECT_F {
        left,
        top: area.top + GAP,
        right: left + width,
        bottom: area.bottom - GAP,
    });
    // SAFETY: the shapes and the colours outlive the calls, and the frame is open.
    unsafe {
        let brush =
            target.CreateSolidColorBrush(&theme.track.mix(theme.accent, mix).d2d(), None)?;
        brush.SetOpacity(canvas.opacity);
        target.FillRoundedRectangle(&track, &brush);
        draw_border(&track, theme, &brush, target);
        let mut before = Matrix3x2::default();
        target.GetTransform(&mut before);
        target.SetTransform(&(Matrix3x2::translation(moved, 0.0) * before));
        let drawn = canvas.cast(knob.rect, knob.radiusX, &theme.knob_shadows);
        brush.SetColor(&theme.knob.mix(theme.on_accent, mix).d2d());
        // a pale one would be seen twice
        let flows = theme.flowing && canvas.opacity == 1.0;
        if !flows {
            target.FillRoundedRectangle(&knob, &brush);
        }
        target.SetTransform(&before);
        drawn?;
        if flows {
            let at = |moved| D2D_RECT_F {
                left: knob.rect.left + moved,
                right: knob.rect.right + moved,
                ..knob.rect
            };
            let behind = at(way * look.behind.value(now));
            let knob = round(at(moved));
            flow::fill(&knob, behind, &brush, target)?;
        }
        if focused {
            draw_focus(&track, theme, &brush, target);
        }
    }
    Ok(())
}
