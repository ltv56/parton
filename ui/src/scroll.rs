use std::ops::Range;
use std::time::{Duration, Instant};

use parton::Motion;
use windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT;
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETWHEELSCROLLLINES, SystemParametersInfoW, WHEEL_DELTA,
};

use crate::layout::Place;
use crate::list::Rows;
use crate::ui::{Canvas, sharp};
use crate::{Area, Key};
use windows::core::Result;

/// For each line that Windows wants for one notch of the wheel. With the usual 3 lines it is as far as in a browser.
const LINE: f32 = 32.0;
/// The part at the right edge that belongs to the bar.
pub(crate) const BAR: f32 = 12.0;
const THUMB: f32 = 6.0;
/// Short enough for a long list, and still something to take hold of.
const SHORTEST: f32 = 32.0;
const GLIDE: Duration = Duration::from_millis(200);

/// A part of the window that shows a piece of what is in it.
pub(crate) struct Scroll<Id> {
    pub(crate) id: Id,
    /// For a screen reader.
    pub(crate) number: usize,
    /// Where it is when the one around it is at its top.
    home: Place,
    /// When it is a list.
    pub(crate) rows: Option<Rows>,
    /// Each row that is there has one, for outside of the app. It is not used again for another one.
    pub(crate) row_numbers: Vec<usize>,
    /// How high all that is in it is.
    content: f32,
    /// Where it is going, from 0 at the top.
    to: f32,
    at: Motion,
    /// Where it was at the last look.
    now: f32,
    /// Where it is now.
    area: Area,
    /// How far up it moves what is in it, with all that are around it.
    pub(crate) up: f32,
    /// What can be seen of it.
    pub(crate) window: Area,
}

impl<Id: PartialEq> Scroll<Id> {
    /// `done` are the others that are made already, and `next` is a number that nothing has yet.
    pub(crate) fn new(
        id: Id,
        rows: Option<Rows>,
        before: &[Self],
        done: &[Self],
        next: &mut usize,
    ) -> Self {
        // Two should not have the same `id`. When they do, they still need two numbers.
        let is_free = |old: &Self| done.iter().all(|new| new.number != old.number);
        let old = before.iter().find(|old| old.id == id && is_free(old));
        let mut new = || {
            *next += 1;
            *next - 1
        };
        let there = rows.iter().flat_map(|rows| rows.there.clone());
        let row_numbers = there.map(|row| {
            old.and_then(|old| old.row_number(row))
                .unwrap_or_else(&mut new)
        });
        let row_numbers = row_numbers.collect();
        Self {
            id,
            number: old.map_or_else(new, |old| old.number),
            home: Place::default(),
            rows,
            row_numbers,
            content: 0.0,
            to: old.map_or(0.0, |old| old.to),
            at: old.map_or(Motion::new(0.0), |old| old.at),
            now: old.map_or(0.0, |old| old.now),
            area: Area::default(),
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
        self.area = self.home.area.up(up);
        self.window = self.area;
        if let Some(outer) = outer {
            self.window = self.window.both(outer.window);
        }
        self.up = up + self.now;
    }

    pub(crate) fn home(&self) -> Place {
        self.home
    }

    pub(crate) fn row_number(&self, row: usize) -> Option<usize> {
        let first = self.rows.as_ref()?.there.start;
        self.row_numbers.get(row.checked_sub(first)?).copied()
    }

    /// The rows that can be seen now, when the list has this many.
    pub(crate) fn rows_seen(&self, count: usize, height: f32) -> Range<usize> {
        Rows::seen(count, height, self.now, self.height())
    }

    /// The user scrolled to rows that are not there.
    pub(crate) fn wants_rows(&self) -> bool {
        let Some(rows) = &self.rows else {
            return false;
        };
        !rows.has(&self.rows_seen(rows.count, rows.height))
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

    /// Goes as far as it needs to show all of `area`, and the line around the focus. That is where it is when nothing is
    /// scrolled. Returns where it is after that.
    pub(crate) fn reveal(&mut self, area: Area, now: Instant) -> Area {
        const ROOM: f32 = 8.0;
        let lowest = area.top - ROOM - self.home.area.top;
        let highest = area.bottom + ROOM - self.home.area.bottom;
        // the top of it, when it is higher than all that can be seen
        self.go(self.to.max(highest).min(lowest), true, now);
        area.up(self.to)
    }

    /// Returns whether it uses the key.
    pub(crate) fn key(&mut self, key: Key, now: Instant) -> bool {
        // a bit of the page before stays there, to find the place again
        let page = (self.height() - LINE).max(LINE);
        let to = match key {
            Key::Up => self.to - LINE,
            Key::Down => self.to + LINE,
            Key::PageUp => self.to - page,
            Key::PageDown => self.to + page,
            Key::Home => 0.0,
            Key::End => self.end(),
            Key::Left | Key::Right => return false,
        };
        self.go(to, true, now)
    }

    /// Returns whether that is somewhere else.
    fn go(&mut self, to: f32, glide: bool, now: Instant) -> bool {
        let to = to.clamp(0.0, self.end());
        if to == self.to {
            return false;
        }
        if glide {
            self.to = to;
            self.at.spring_to(to, GLIDE, now);
        } else {
            self.jump(to);
        }
        true
    }

    /// What the user can take hold of. None when all of it is seen.
    pub(crate) fn thumb(&self) -> Option<Area> {
        let (from, length, free) = self.track()?;
        let top = from + free * self.now / self.end();
        let right = self.area.right - (BAR - THUMB) / 2.0;
        Some(Area {
            left: right - THUMB,
            top,
            right,
            bottom: top + length,
        })
    }

    /// Where the thumb starts, how long it is, and how far it can go.
    fn track(&self) -> Option<(f32, f32, f32)> {
        const GAP: f32 = (BAR - THUMB) / 2.0;
        let room = self.height() - 2.0 * GAP;
        if self.end() <= 0.0 || room <= 0.0 {
            return None;
        }
        let length = (room * self.height() / self.content)
            .max(SHORTEST)
            .min(room);
        Some((self.area.top + GAP, length, room - length))
    }

    pub(crate) fn is_on_bar(&self, (x, y): (f32, f32)) -> bool {
        self.window.contains((x, y)) && x >= self.area.right - BAR && self.track().is_some()
    }

    /// Where its bar is.
    pub(crate) fn bar(&self) -> Area {
        let bar = Area {
            left: self.area.right - BAR,
            ..self.area
        };
        bar.both(self.window)
    }

    /// The mouse went down on the bar. Next to the thumb it goes on by a page. Returns how far below the top of the
    /// thumb the mouse has it.
    pub(crate) fn take(&mut self, y: f32, now: Instant) -> Option<f32> {
        let thumb = self.thumb()?;
        if (thumb.top..thumb.bottom).contains(&y) {
            return Some(y - thumb.top);
        }
        let page = if y < thumb.top {
            -self.height()
        } else {
            self.height()
        };
        self.go(self.to + page, true, now);
        None
    }

    /// The mouse has the thumb, and is at `y` now.
    pub(crate) fn drag(&mut self, y: f32, grip: f32, now: Instant) {
        if let Some((from, _, free)) = self.track()
            && free > 0.0
        {
            self.go((y - grip - from) / free * self.end(), false, now);
        }
    }

    /// Clearer with the mouse on it.
    pub(crate) fn draw(&self, thumb: Area, lit: bool, canvas: &Canvas) -> Result<()> {
        let Canvas { target, theme, .. } = *canvas;
        let alpha = if lit || theme.border.alpha > 0.0 {
            0.6
        } else {
            0.28
        };
        let shape = D2D1_ROUNDED_RECT {
            rect: sharp(thumb, target),
            radiusX: THUMB / 2.0,
            radiusY: THUMB / 2.0,
        };
        // SAFETY: the shape and the colour outlive the calls, and the frame is open.
        unsafe {
            let ink = theme.on_window.with_alpha(alpha).d2d();
            let brush = target.CreateSolidColorBrush(&ink, None)?;
            target.FillRoundedRectangle(&shape, &brush);
        }
        Ok(())
    }

    /// Without gliding.
    pub(crate) fn arrive(&mut self) {
        self.jump(self.to);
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
