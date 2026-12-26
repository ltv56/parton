use std::ops::Range;

use crate::Item;

/// Many rows of the same height, of which only a few are there. Get it from [`Ui::list`](crate::Ui::list).
///
/// It scrolls like a [`Group`](crate::Group) with `scroll`: it takes the height that is left, and has a bar at its right
/// edge.
pub struct List<Id> {
    pub(crate) id: Id,
    pub(crate) rows: Rows,
    pub(crate) items: Vec<Item<Id>>,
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
