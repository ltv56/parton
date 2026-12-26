use std::cell::Cell;

use crate::Area;

/// The part of the window that is not up to date.
///
/// It is one rectangle around everything: Windows also passes on only one.
pub(crate) struct Stale(Cell<Part>);

#[derive(Clone, Copy)]
enum Part {
    None,
    Some(Area),
    All,
}

impl Stale {
    pub(crate) fn all() -> Self {
        Self(Cell::new(Part::All))
    }

    pub(crate) fn add_all(&self) {
        self.0.set(Part::All);
    }

    /// `window` is the size of it. What is outside can't be seen.
    pub(crate) fn add(&self, area: Area, window: (f32, f32)) {
        // The app did not say yet how large it is.
        if window == (0.0, 0.0) {
            return self.add_all();
        }
        let area = area.both(Area {
            left: 0.0,
            top: 0.0,
            right: window.0,
            bottom: window.1,
        });
        if area.left >= area.right || area.top >= area.bottom {
            return;
        }
        self.0.set(match self.0.get() {
            Part::None => Part::Some(area),
            Part::Some(old) => Part::Some(old.around(area)),
            Part::All => Part::All,
        });
    }

    /// A frame was drawn, all of it or only `part`.
    pub(crate) fn drawn(&self, part: Option<Area>, window: (f32, f32)) {
        // The edges of the part are whole pixels, and come from a division.
        const ALMOST: f32 = 0.1;
        let there = |stale: Area, part: Area| {
            stale.left >= part.left - ALMOST
                && stale.top >= part.top - ALMOST
                && stale.right <= part.right + ALMOST
                && stale.bottom <= part.bottom + ALMOST
        };
        let done = match (part, self.area(window)) {
            (Some(part), Some(stale)) => there(stale, part),
            _ => true,
        };
        if done {
            self.0.set(Part::None);
        }
    }

    pub(crate) fn is_none(&self) -> bool {
        matches!(self.0.get(), Part::None)
    }

    pub(crate) fn area(&self, window: (f32, f32)) -> Option<Area> {
        match self.0.get() {
            Part::None => None,
            Part::Some(area) => Some(area),
            Part::All => Some(Area {
                left: 0.0,
                top: 0.0,
                right: window.0,
                bottom: window.1,
            }),
        }
    }
}
