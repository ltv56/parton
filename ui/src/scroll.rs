use std::time::{Duration, Instant};

use parton::{Motion, animations_enabled};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETWHEELSCROLLLINES, SystemParametersInfoW, WHEEL_DELTA,
};

use crate::Area;
use crate::layout::Place;

/// For each line that Windows wants for one notch of the wheel. With the usual 3 lines it is as far as in a browser.
const LINE: f32 = 32.0;
const GLIDE: Duration = Duration::from_millis(200);

/// A part of the window that shows a piece of what is in it.
pub(crate) struct Scroll<Id> {
    pub(crate) id: Id,
    /// Where it is when the one around it is at its top.
    home: Place,
    /// How high all that is in it is.
    content: f32,
    /// Where it is going, from 0 at the top.
    to: f32,
    at: Motion,
    /// Where it was at the last look.
    now: f32,
    /// How far up it moves what is in it, with all that are around it.
    pub(crate) up: f32,
    /// What can be seen of it.
    pub(crate) window: Area,
}

impl<Id: PartialEq> Scroll<Id> {
    pub(crate) fn new(id: Id, before: &[Self]) -> Self {
        let old = before.iter().find(|old| old.id == id);
        Self {
            id,
            home: Place::default(),
            content: 0.0,
            to: old.map_or(0.0, |old| old.to),
            at: old.map_or(Motion::new(0.0), |old| old.at),
            now: old.map_or(0.0, |old| old.now),
            up: 0.0,
            window: Area::default(),
        }
    }
}

impl<Id> Scroll<Id> {
    pub(crate) fn place(&mut self, home: Place, content: f32) {
        self.home = home;
        self.content = content;
        // Some of it may have gone away.
        if self.to > self.end() {
            self.jump(self.end());
        }
    }

    /// `outer` has all that come before it, and the one around it is one of them.
    pub(crate) fn settle(&mut self, outer: &[Self], now: Instant) {
        self.now = self.at.value(now).clamp(0.0, self.end());
        let outer = self.home.inside.map(|at| &outer[at]);
        let up = outer.map_or(0.0, |outer| outer.up);
        self.window = self.home.area.up(up);
        if let Some(outer) = outer {
            self.window = self.window.both(outer.window);
        }
        self.up = up + self.now;
    }

    pub(crate) fn is_moving(&self) -> bool {
        self.now != self.to
    }

    pub(crate) fn outer(&self) -> Option<usize> {
        self.home.inside
    }

    /// `turned` is what Windows says. Returns whether there was any way left to go.
    pub(crate) fn wheel(&mut self, turned: i16, now: Instant) -> bool {
        let step = wheel_lines().map_or(self.height(), |lines| lines as f32 * LINE);
        let to = self.to - f32::from(turned) / WHEEL_DELTA as f32 * step;
        // A touchpad sends small steps that are smooth already.
        let notches = i32::from(turned) % WHEEL_DELTA as i32 == 0;
        self.go(to, notches, now)
    }

    /// Returns whether that is somewhere else.
    fn go(&mut self, to: f32, glide: bool, now: Instant) -> bool {
        let to = to.clamp(0.0, self.end());
        if to == self.to {
            return false;
        }
        if glide && animations_enabled() {
            self.to = to;
            self.at.spring_to(to, GLIDE, now);
        } else {
            self.jump(to);
        }
        true
    }

    fn jump(&mut self, to: f32) {
        self.to = to;
        self.at = Motion::new(to);
    }

    fn height(&self) -> f32 {
        self.home.area.bottom - self.home.area.top
    }

    /// How far it can go.
    fn end(&self) -> f32 {
        (self.content - self.height()).max(0.0)
    }
}

/// How many lines the user wants for one notch of the wheel. None for a whole page.
pub(crate) fn wheel_lines() -> Option<u32> {
    let mut lines = 3_u32;
    let into = Some((&raw mut lines).cast());
    // SAFETY: Windows writes one number to `lines`.
    let _ = unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, into, Default::default()) };
    (lines != u32::MAX).then_some(lines)
}
