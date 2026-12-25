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
    curve: Curve,
}

#[derive(Clone, Copy, Debug)]
enum Curve {
    EaseOut,
    /// A critically damped spring that starts with this `speed`, in units per second.
    Spring {
        speed: f32,
    },
}

/// How stiff a spring is for its duration. When the time is up, a spring that started from a
/// standstill has less than 1/1000 of the way left, so ending there does not show.
const STIFFNESS: f32 = 10.0;

impl Motion {
    /// Stands still at `value`.
    pub fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            start: None,
            duration: Duration::ZERO,
            curve: Curve::EaseOut,
        }
    }

    /// Moves from the current value to `target`: fast at first, then slower. A `duration` of zero
    /// goes there at once.
    pub fn ease_to(&mut self, target: f32, duration: Duration, now: Instant) {
        self.go(target, duration, now, Curve::EaseOut);
    }

    /// Moves to `target` like a damped spring. The speed it already has carries over, so changing
    /// the target halfway does not jerk. From a standstill it starts slowly and does not go too
    /// far. When it comes in fast it can go past the target once, so clamp a value with a limit.
    pub fn spring_to(&mut self, target: f32, duration: Duration, now: Instant) {
        let speed = self.at(now).1;
        self.go(target, duration, now, Curve::Spring { speed });
    }

    fn go(&mut self, target: f32, duration: Duration, now: Instant, curve: Curve) {
        *self = Self {
            from: self.value(now),
            to: target,
            start: Some(now),
            duration,
            curve,
        };
    }

    /// The value at `now`. It is exactly the target once the time is up.
    pub fn value(&self, now: Instant) -> f32 {
        self.at(now).0
    }

    /// The value and the speed.
    fn at(&self, now: Instant) -> (f32, f32) {
        let Some(elapsed) = self.elapsed(now) else {
            return (self.to, 0.0);
        };
        let (elapsed, duration) = (elapsed.as_secs_f32(), self.duration.as_secs_f32());
        let way = self.from - self.to;
        let (away, speed) = match self.curve {
            Curve::EaseOut => {
                let left = 1.0 - elapsed / duration;
                (way * left.powi(3), -3.0 * way * left.powi(2) / duration)
            }
            Curve::Spring { speed } => {
                let stiffness = STIFFNESS / duration;
                let pull = speed + stiffness * way;
                let decay = (-stiffness * elapsed).exp();
                (
                    (way + pull * elapsed) * decay,
                    (speed - stiffness * pull * elapsed) * decay,
                )
            }
        };
        (self.to + away, speed)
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

    /// How far `motion` moves in the millisecond after `now`.
    fn step(motion: &Motion, now: Instant) -> f32 {
        motion.value(now + ms(1)) - motion.value(now)
    }

    #[test]
    fn a_spring_starts_slowly_and_ends_on_time() {
        let start = Instant::now();
        let mut motion = Motion::new(0.0);
        motion.spring_to(100.0, ms(500), start);
        assert_eq!(motion.value(start), 0.0);
        assert!(step(&motion, start) < 0.1);
        let mut last = 0.0;
        for at in 1..500 {
            let value = motion.value(start + ms(at));
            assert!(value > last && value < 100.0, "{value} at {at} ms");
            last = value;
        }
        // the last step must not show
        assert!(last > 99.9, "{last}");
        assert_eq!(motion.value(start + ms(500)), 100.0);
        assert!(!motion.is_moving(start + ms(500)));
    }

    #[test]
    fn a_spring_keeps_the_speed_when_the_target_changes() {
        let start = Instant::now();
        for turn in [20, 60, 150] {
            for springy in [true, false] {
                let turn = start + ms(turn);
                let mut motion = Motion::new(0.0);
                if springy {
                    motion.spring_to(1000.0, ms(300), start);
                } else {
                    motion.ease_to(1000.0, ms(300), start);
                }
                let (value, before) = (motion.value(turn), step(&motion, turn - ms(1)));
                motion.spring_to(0.0, ms(300), turn);
                assert_eq!(motion.value(turn), value);
                let after = step(&motion, turn);
                assert!((after - before).abs() < 1.0, "{before} then {after}");
                assert_eq!(motion.value(turn + ms(300)), 0.0);
            }
        }
    }

    #[test]
    fn a_fast_spring_goes_past_the_target_once() {
        let start = Instant::now();
        let mut motion = Motion::new(0.0);
        motion.ease_to(100.0, ms(100), start);
        motion.spring_to(10.0, ms(300), start + ms(2));
        let values = (3..302).map(|at| motion.value(start + ms(at)));
        let sides: Vec<bool> = values.map(|value| value > 10.0).collect();
        assert_eq!(
            sides.windows(2).filter(|pair| pair[0] != pair[1]).count(),
            1
        );
        assert_eq!(motion.value(start + ms(302)), 10.0);
    }

    #[test]
    fn a_spring_without_duration_goes_there_at_once() {
        let start = Instant::now();
        let mut motion = Motion::new(0.0);
        motion.ease_to(100.0, ms(100), start);
        motion.spring_to(5.0, Duration::ZERO, start + ms(10));
        assert_eq!(motion.value(start + ms(10)), 5.0);
        // and it has no speed left to carry over
        motion.spring_to(6.0, ms(100), start + ms(20));
        assert!(step(&motion, start + ms(20)) < 0.02);
    }
}
