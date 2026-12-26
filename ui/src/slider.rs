use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT;
use windows::core::Result;
use windows_text::TextLayout;

use crate::ui::{Canvas, Key, Look, draw_border, draw_focus, sharp};
use crate::{Area, Theme, flow, shadow, tip};

pub(crate) const HEIGHT: f32 = 32.0;
/// It gets as wide as there is room for, but not smaller than this.
pub(crate) const SMALLEST: f32 = 120.0;
/// Of the knob.
const RADIUS: f32 = 12.0;
/// How much further out the knob goes while it is held.
const GROW: f32 = 2.4;
const LINE: f32 = 6.0;

/// A knob on a line, for a number that does not have to be exact.
///
/// It moves nothing by itself. [`Ui::new_value`](crate::Ui::new_value) tells the app where the user wants it, and
/// the app says with [`Ui::show`](crate::Ui::show) where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Slider<Id> {
    pub(crate) id: Id,
    pub(crate) name: String,
    pub(crate) enabled: bool,
    pub(crate) text: String,
    value: f64,
    from: f64,
    to: f64,
    step: f64,
}

impl<Id> Slider<Id> {
    /// Goes from 0 to 1. `id` is how the app knows it from the others, so no two may have the same. `name` is
    /// for screen readers: most often it is the text of the label next to it.
    pub fn new(id: Id, name: impl Into<String>, value: f64) -> Self {
        Self {
            id,
            name: name.into(),
            enabled: true,
            text: String::new(),
            value,
            from: 0.0,
            to: 1.0,
            step: 0.0,
        }
    }

    pub fn range(mut self, from: f64, to: f64) -> Self {
        (self.from, self.to) = (from, to);
        self
    }

    /// Only values that are a number of steps away from the start, and the end. An arrow key goes one step.
    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    /// How the value reads, such as "80%". It is above the knob while the user holds it, and screen readers say it.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    /// False when it can't be used now. It is there, but pale, and neither the mouse nor the keyboard reaches it.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Where it starts and ends. Both are the same when the app gave something that is no range.
    pub(crate) fn ends(&self) -> (f64, f64) {
        if self.from < self.to && (self.to - self.from).is_finite() {
            (self.from, self.to)
        } else if self.from.is_finite() {
            (self.from, self.from)
        } else {
            (0.0, 0.0)
        }
    }

    /// Always between the ends.
    pub(crate) fn value(&self) -> f64 {
        let (from, to) = self.ends();
        if self.value.is_nan() {
            return from;
        }
        self.value.clamp(from, to)
    }

    /// Where the knob is, from 0 to 1.
    pub(crate) fn part(&self) -> f32 {
        let (from, to) = self.ends();
        if from == to {
            return 0.0;
        }
        ((self.value() - from) / (to - from)) as f32
    }

    pub(crate) fn at(mut self, value: f64) -> Self {
        self.value = value;
        self
    }

    /// None when it can stop anywhere.
    fn one_step(&self) -> Option<f64> {
        Some(self.step).filter(|step| step.is_finite() && *step > 0.0)
    }

    /// The closest value that it can have.
    pub(crate) fn closest(&self, value: f64) -> f64 {
        let (from, to) = self.ends();
        let Some(step) = self.one_step() else {
            return value.clamp(from, to);
        };
        // the end may be no whole number of steps away
        if value >= to {
            return to;
        }
        (from + ((value - from) / step).round() * step).clamp(from, to)
    }

    /// For an arrow key, and for Page Up and Page Down.
    pub(crate) fn steps(&self) -> (f64, f64) {
        let (from, to) = self.ends();
        let all = to - from;
        match self.one_step() {
            Some(step) => (step, step.max(all / 10.0)),
            None => (all / 100.0, all / 10.0),
        }
    }

    pub(crate) fn after(&self, key: Key) -> f64 {
        let ((small, large), (from, to)) = (self.steps(), self.ends());
        let value = self.value();
        self.closest(match key {
            Key::Left | Key::Down => value - small,
            Key::Right | Key::Up => value + small,
            Key::PageDown => value - large,
            Key::PageUp => value + large,
            Key::Home => from,
            Key::End => to,
        })
    }

    /// With the middle of the knob here.
    pub(crate) fn value_at(&self, x: f32, area: Area) -> f64 {
        let (first, width) = way(area.left, area.right);
        let part = if width > 0.0 {
            (x - first) / width
        } else {
            0.0
        };
        let (from, to) = self.ends();
        self.closest(from + f64::from(part) * (to - from))
    }

    /// How far the mouse is from the middle of the knob, or 0 when it is not on the knob.
    pub(crate) fn grip(&self, x: f32, area: Area) -> f32 {
        let (first, width) = way(area.left, area.right);
        let off = x - (first + self.part() * width);
        if off.abs() <= RADIUS { off } else { 0.0 }
    }
}

/// Where the middle of the knob can be: the first place, and how far it goes from there.
fn way(left: f32, right: f32) -> (f32, f32) {
    (left + RADIUS, (right - left - 2.0 * RADIUS).max(0.0))
}

/// Around the knob, as large as it is at rest.
pub(crate) fn knob(area: Area, part: f32) -> Area {
    let (first, width) = way(area.left, area.right);
    let x = first + part.clamp(0.0, 1.0) * width;
    let y = (area.top + area.bottom) / 2.0;
    Area {
        left: x - RADIUS,
        top: y - RADIUS,
        right: x + RADIUS,
        bottom: y + RADIUS,
    }
}

/// How far from the knob something is drawn: its shadow, and its value above it while the user moves it.
pub(crate) fn reach(text: &TextLayout, theme: &Theme) -> f32 {
    let (width, height) = tip::size(text);
    let shadow = shadow::reach(&theme.knob_shadows) + GROW;
    width.max(height + tip::GAP).max(shadow) + 1.0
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
    let round = |left, right, middle: f32, radius| D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left,
            top: middle - radius,
            right,
            bottom: middle + radius,
        },
        radiusX: radius,
        radiusY: radius,
    };
    let (first, width) = way(area.left, area.right);
    let x = first + look.on.value(now).clamp(0.0, 1.0) * width;
    let y = (area.top + area.bottom) / 2.0;
    let line = |left, right| round(left, right, y, LINE / 2.0);
    let radius = RADIUS + GROW * look.press.value(now);
    let knob = round(x - radius, x + radius, y, radius);
    let held = look.press.value(now).clamp(0.0, 1.0);
    let value = (text.metrics().width > 0.0 && held > 0.0).then(|| {
        // around the knob before it grew, so it does not move up and down
        let knob = Area {
            left: x - RADIUS,
            top: y - RADIUS,
            right: x + RADIUS,
            bottom: y + RADIUS,
        };
        tip::above(knob, tip::size(text), canvas.window)
    });
    let flows = theme.flowing && canvas.opacity == 1.0;
    // Through a pale knob the line would be seen.
    let hidden = if canvas.opacity < 1.0 { radius } else { 0.0 };
    // SAFETY: the shapes and the colours outlive the calls, and the frame is open.
    unsafe {
        let brush = target.CreateSolidColorBrush(&theme.track.d2d(), None)?;
        brush.SetOpacity(canvas.opacity);
        let (before, after) = (line(area.left, x - hidden), line(x + hidden, area.right));
        for (line, color) in [(before, theme.accent), (after, theme.track)] {
            if line.rect.right > line.rect.left {
                brush.SetColor(&color.d2d());
                target.FillRoundedRectangle(&line, &brush);
                draw_border(&line, theme, &brush, target);
            }
        }
        canvas.cast(knob.rect, radius, &theme.knob_shadows)?;
        let color = match value {
            // what is written on the drop has to fit its colour
            Some(_) if flows => theme.handle.mix(theme.accent, held),
            _ => theme.handle,
        };
        brush.SetColor(&color.d2d());
        target.FillRoundedRectangle(&knob, &brush);
        if let Some(value) = value.filter(|_| flows) {
            let there = sharp(value, target);
            let drop = flow::rise(&knob, there, held, &brush, target)?;
            let up = (drop.top + drop.bottom - there.top - there.bottom) / 2.0;
            let along = (drop.left + drop.right - there.left - there.right) / 2.0;
            let place = D2D_RECT_F {
                left: there.left + along,
                top: there.top + up,
                ..there
            };
            brush.SetColor(&theme.on_accent.d2d());
            brush.SetOpacity(held);
            tip::write(place, text, &brush, target);
            brush.SetOpacity(1.0);
        }
        if focused {
            draw_focus(&knob, theme, &brush, target);
        }
    }
    if let Some(value) = value.filter(|_| !flows) {
        tip::draw(value, text, held, canvas)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slider(value: f64) -> Slider<()> {
        Slider::new((), "Cỡ", value)
    }

    #[test]
    fn a_value_is_a_number_of_steps_away_or_the_end() {
        let slider = slider(0.0).range(10.0, 20.0).step(3.0);
        let closest = [9.0, 11.0, 12.0, 18.0, 19.4, 20.0, 99.0].map(|value| slider.closest(value));
        assert_eq!(closest, [10.0, 10.0, 13.0, 19.0, 19.0, 20.0, 20.0]);
        let smooth = self::slider(0.0);
        assert_eq!(
            [0.123, 1.5, -1.0].map(|value| smooth.closest(value)),
            [0.123, 1.0, 0.0]
        );
    }

    #[test]
    fn keys_go_in_steps() {
        let all = [
            Key::Left,
            Key::Down,
            Key::Right,
            Key::Up,
            Key::PageDown,
            Key::PageUp,
            Key::Home,
            Key::End,
        ];
        let percent = slider(50.0).range(0.0, 100.0).step(5.0);
        let after = all.map(|key| percent.after(key));
        assert_eq!(after, [45.0, 45.0, 55.0, 55.0, 40.0, 60.0, 0.0, 100.0]);
        let smooth = slider(50.0).range(0.0, 100.0);
        let after = all.map(|key| smooth.after(key));
        assert_eq!(after, [49.0, 49.0, 51.0, 51.0, 40.0, 60.0, 0.0, 100.0]);
        // never less than one step
        let few = slider(1.0).range(0.0, 3.0).step(1.0);
        assert_eq!(
            [Key::PageUp, Key::PageDown].map(|key| few.after(key)),
            [2.0, 0.0]
        );
        assert_eq!(slider(1.0).after(Key::Right), 1.0);
    }

    #[test]
    fn strange_numbers_do_no_harm() {
        let area = Area {
            left: 0.0,
            top: 0.0,
            right: 10.0,
            bottom: 32.0,
        };
        let none = [
            slider(f64::NAN),
            slider(5.0).range(3.0, 3.0),
            slider(5.0).range(3.0, 1.0),
            slider(5.0).range(f64::NAN, 1.0),
            slider(5.0).range(0.0, f64::INFINITY),
            slider(5.0).range(f64::NEG_INFINITY, 0.0),
            slider(5.0).range(f64::MIN, f64::MAX),
        ];
        for slider in none {
            assert_eq!(slider.part(), 0.0, "{slider:?}");
            for value in [
                slider.value(),
                slider.after(Key::Up),
                slider.value_at(5.0, area),
            ] {
                assert!(value.is_finite(), "{slider:?}");
            }
        }
        for step in [f64::NAN, -1.0, f64::INFINITY] {
            let value = slider(0.5).step(step).after(Key::Right);
            assert!((0.0..=1.0).contains(&value), "{step}: {value}");
        }
    }
}
