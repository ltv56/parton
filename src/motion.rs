use std::time::{Duration, Instant};

/// A number on its way to a target: an opacity, a position, a size.
///
/// It has no timer. The app asks for the value whenever it draws, so a late or missing frame does
/// not change where the value is. Read the clock once for each frame and use that time for
/// everything in it.
///
/// ```
/// use parton::Motion;
/// use std::time::{Duration, Instant};
///
/// let start = Instant::now();
/// let mut opacity = Motion::new(0.0);
/// opacity.ease_to(1.0, Duration::from_millis(200), start);
///
/// let later = start + Duration::from_millis(200);
/// assert_eq!(opacity.value(later), 1.0);
/// assert!(!opacity.is_moving(later)); // the app can stop its timer
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    from: f32,
    to: f32,
    /// `None` when it stands still at `to`.
    start: Option<Instant>,
    duration: Duration,
}

impl Motion {
    /// Stands still at `value`.
    pub fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            start: None,
            duration: Duration::ZERO,
        }
    }

    /// Moves from the current value to `target`: fast at first, then slower. A `duration` of zero
    /// goes there at once.
    pub fn ease_to(&mut self, target: f32, duration: Duration, now: Instant) {
        *self = Self {
            from: self.value(now),
            to: target,
            start: Some(now),
            duration,
        };
    }

    /// The value at `now`. It is exactly the target once the time is up.
    pub fn value(&self, now: Instant) -> f32 {
        match self.elapsed(now) {
            Some(elapsed) => {
                let left = 1.0 - elapsed.as_secs_f32() / self.duration.as_secs_f32();
                self.to + (self.from - self.to) * left.powi(3)
            }
            None => self.to,
        }
    }

    /// Whether the value still changes after `now`.
    pub fn is_moving(&self, now: Instant) -> bool {
        self.elapsed(now).is_some()
    }

    /// `None` when the time is up.
    fn elapsed(&self, now: Instant) -> Option<Duration> {
        let elapsed = now.saturating_duration_since(self.start?);
        (elapsed < self.duration).then_some(elapsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn a_new_motion_stands_still() {
        let now = Instant::now();
        let motion = Motion::new(7.0);
        assert_eq!(motion.value(now), 7.0);
        assert!(!motion.is_moving(now));
    }

    #[test]
    fn easing_slows_down_towards_the_target() {
        let start = Instant::now();
        let mut motion = Motion::new(60.0);
        motion.ease_to(260.0, ms(200), start);
        assert_eq!(motion.value(start), 60.0);
        // seven eighths of the way in half the time
        assert_eq!(motion.value(start + ms(100)), 235.0);
        assert!(motion.is_moving(start + ms(199)));
        assert!(!motion.is_moving(start + ms(200)));
        for late in [200, 201, 1_000_000_000] {
            assert_eq!(motion.value(start + ms(late)), 260.0);
        }
    }

    #[test]
    fn a_new_target_starts_from_the_current_value() {
        let start = Instant::now();
        let mut motion = Motion::new(0.0);
        motion.ease_to(80.0, ms(200), start);
        let turn = start + ms(100);
        motion.ease_to(-10.0, ms(50), turn);
        assert_eq!(motion.value(turn), 70.0);
        assert_eq!(motion.value(turn + ms(50)), -10.0);
    }

    #[test]
    fn no_duration_goes_there_at_once() {
        let now = Instant::now();
        let mut motion = Motion::new(0.0);
        motion.ease_to(5.0, Duration::ZERO, now);
        assert_eq!(motion.value(now), 5.0);
        assert!(!motion.is_moving(now));
    }

    #[test]
    fn a_time_before_the_start_counts_as_the_start() {
        let start = Instant::now() + ms(500);
        let mut motion = Motion::new(1.0);
        motion.ease_to(2.0, ms(100), start);
        assert_eq!(motion.value(start - ms(100)), 1.0);
        assert!(motion.is_moving(start - ms(100)));
    }
}
