use std::ops::Range;

use windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT;
use windows::core::Result;

use crate::ui::{Canvas, draw_focus, grown, sharp};
use crate::{Area, Item, Key};

/// How wide the edge of the chosen row is.
const EDGE: f32 = 2.0;
/// The line around the focus is in the row, there is no room outside.
const FOCUS_IN: f32 = 6.0;

/// Many rows of the same height, of which only a few are there. Get it from [`Ui::list`](crate::Ui::list).
///
/// It scrolls like a [`Group`](crate::Group) with `scroll`: it takes the height that is left, and has a bar at its right
/// edge.
pub struct List<Id> {
    pub(crate) id: Id,
    /// The name of a list with a chosen row, and that row.
    pub(crate) choice: Option<(String, Option<usize>)>,
    pub(crate) rows: Rows,
    pub(crate) items: Vec<Item<Id>>,
    /// The room for the scroll bar.
    pub(crate) bar: f32,
}

impl<Id> List<Id> {
    /// Lets the user choose a row, with the mouse and with the arrow keys. `row` is the one that is chosen now. `name`
    /// is for screen readers.
    ///
    /// The user can want another row at any time: [`Ui::new_row`](crate::Ui::new_row) tells you. The whole list is one
    /// stop for the Tab key, and what is in the chosen row comes after it.
    pub fn chosen(mut self, name: impl Into<String>, row: Option<usize>) -> Self {
        let row = row.filter(|row| *row < self.rows.count);
        self.choice = Some((name.into(), row));
        self
    }

    /// For one that is as high as all its rows.
    pub(crate) fn without_bar(mut self) -> Self {
        self.bar = 0.0;
        self
    }
}

/// What is behind the rows of a list with a chosen one. It is as high as all rows together.
#[derive(PartialEq)]
pub(crate) struct Choosing<Id> {
    pub(crate) id: Id,
    pub(crate) name: String,
    pub(crate) rows: Rows,
    pub(crate) chosen: Option<usize>,
    /// The room for the scroll bar.
    pub(crate) bar: f32,
}

impl<Id> Choosing<Id> {
    /// Where a row is when the list is at `area`.
    pub(crate) fn row(&self, area: Area, row: usize) -> Area {
        let top = area.top + row as f32 * self.rows.height;
        Area {
            top,
            bottom: top + self.rows.height,
            ..area
        }
    }

    pub(crate) fn row_at(&self, area: Area, y: f32) -> Option<usize> {
        let row = (y - area.top) / self.rows.height;
        (row >= 0.0 && row < self.rows.count as f32).then_some(row as usize)
    }

    /// Where a key goes from the row `from`, when `room` can be seen. None when it is not for the list.
    pub(crate) fn after(&self, from: Option<usize>, key: Key, room: f32) -> Option<usize> {
        let last = self.rows.count.checked_sub(1)?;
        // one row less, to find the place again
        let page = ((room / self.rows.height) as usize)
            .saturating_sub(1)
            .max(1);
        let to = match (key, from) {
            (Key::Left | Key::Right, _) => return None,
            (Key::Home, _) => 0,
            (Key::End, _) => last,
            (_, None) => 0,
            (Key::Up, Some(row)) => row.saturating_sub(1),
            (Key::Down, Some(row)) => row + 1,
            (Key::PageUp, Some(row)) => row.saturating_sub(page),
            (Key::PageDown, Some(row)) => row + page,
        };
        Some(to.min(last))
    }

    /// `hot` is the row under the mouse, and `seen` what can be seen of the list.
    pub(crate) fn draw(
        &self,
        (area, seen): (Area, Area),
        hot: Option<usize>,
        focused: bool,
        canvas: &Canvas,
    ) -> Result<()> {
        let Canvas { target, theme, .. } = *canvas;
        let round = |area| D2D1_ROUNDED_RECT {
            rect: sharp(area, target),
            radiusX: theme.button_radius,
            radiusY: theme.button_radius,
        };
        let shape = |row| round(self.row(area, row));
        // SAFETY: the shapes and the colours outlive the calls, and the frame is open.
        unsafe {
            let brush = target.CreateSolidColorBrush(&theme.row_hover.d2d(), None)?;
            if let Some(hot) = hot.filter(|hot| self.chosen != Some(*hot)) {
                target.FillRoundedRectangle(&shape(hot), &brush);
            }
            let Some(chosen) = self.chosen.map(shape) else {
                if focused {
                    draw_focus(&grown(&round(seen), -FOCUS_IN), theme, &brush, target);
                }
                return Ok(());
            };
            brush.SetColor(&theme.row_chosen.d2d());
            target.FillRoundedRectangle(&chosen, &brush);
            if theme.row_edge.alpha > 0.0 {
                brush.SetColor(&theme.row_edge.d2d());
                target.DrawRoundedRectangle(&grown(&chosen, -EDGE / 2.0), &brush, EDGE, None);
            }
            if focused {
                draw_focus(&grown(&chosen, -FOCUS_IN), theme, &brush, target);
            }
        }
        Ok(())
    }
}

/// Which rows of a list are there.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Rows {
    pub(crate) count: usize,
    /// Of one row.
    pub(crate) height: f32,
    pub(crate) there: Range<usize>,
}

impl Rows {
    /// The rows that can be seen when the list is `up` from its top and `room` high.
    pub(crate) fn seen(count: usize, height: f32, up: f32, room: f32) -> Range<usize> {
        // More rows than fit into a window would only be slow.
        if height < 1.0 || !height.is_finite() || room <= 0.0 {
            return 0..0;
        }
        let up = up.min(count as f32 * height - room).max(0.0);
        let first = (up / height) as usize;
        let last = ((up + room) / height).ceil() as usize;
        first.min(count)..last.min(count)
    }

    /// With half as many again above and below, so the app is not asked at each step.
    pub(crate) fn with_more(count: usize, seen: Range<usize>) -> Range<usize> {
        let more = seen.len().div_ceil(2);
        seen.start.saturating_sub(more)..(seen.end + more).min(count)
    }

    pub(crate) fn has(&self, seen: &Range<usize>) -> bool {
        seen.is_empty() || (self.there.start <= seen.start && seen.end <= self.there.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_go_from_row_to_row() {
        let list = |count| Choosing {
            id: (),
            name: String::new(),
            rows: Rows {
                count,
                height: 10.0,
                there: 0..0,
            },
            chosen: None,
            bar: 0.0,
        };
        let after = |from, key| list(100).after(from, key, 55.0);
        assert_eq!(after(Some(7), Key::Up), Some(6));
        assert_eq!(after(Some(0), Key::Up), Some(0));
        assert_eq!(after(Some(7), Key::Down), Some(8));
        assert_eq!(after(Some(99), Key::Down), Some(99));
        assert_eq!(after(Some(7), Key::PageDown), Some(11));
        assert_eq!(after(Some(98), Key::PageDown), Some(99));
        assert_eq!(after(Some(7), Key::PageUp), Some(3));
        assert_eq!(after(Some(2), Key::PageUp), Some(0));
        assert_eq!(after(Some(7), Key::Home), Some(0));
        assert_eq!(after(Some(7), Key::End), Some(99));
        assert_eq!(after(None, Key::Up), Some(0));
        assert_eq!(after(None, Key::End), Some(99));
        assert_eq!(after(Some(7), Key::Right), None);
        // a page is at least one row
        assert_eq!(list(100).after(Some(7), Key::PageDown, 5.0), Some(8));
        assert_eq!(list(0).after(None, Key::Down, 55.0), None);
    }

    #[test]
    fn only_rows_that_can_be_seen_are_there() {
        let seen = |up, room| Rows::seen(100, 10.0, up, room);
        assert_eq!(seen(0.0, 35.0), 0..4);
        assert_eq!(seen(10.0, 30.0), 1..4);
        assert_eq!(seen(9.0, 30.0), 0..4);
        // further than it goes, because rows went away
        assert_eq!(seen(5000.0, 30.0), 97..100);
        assert_eq!(Rows::seen(2, 10.0, 0.0, 35.0), 0..2);
        assert_eq!(Rows::seen(0, 10.0, 0.0, 35.0), 0..0);
        for height in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(Rows::seen(100, height, 0.0, 35.0), 0..0);
        }
        assert_eq!(Rows::with_more(100, 0..4), 0..6);
        assert_eq!(Rows::with_more(100, 50..54), 48..56);
        assert_eq!(Rows::with_more(100, 97..100), 95..100);
    }
}
