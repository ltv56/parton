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
    /// Starts with this `speed`, in units per second.
    Spring {
        speed: f32,
        spring: Spring,
    },
}

/// What pulls a number to its target in [`Motion::swing_to`], for a weight of 1.
///
/// It swings past the target when `damping` is less than twice the square root of `stiffness`, and more
/// often the less there is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    /// How hard it pulls: more is faster.
    pub stiffness: f32,
    /// How much it slows down.
    pub damping: f32,
}

/// When a spring from a standstill stops, it has less than this part of the way left, so it does not
/// show.
const LEFT: f64 = 1.0 / 2000.0;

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
        // as stiff as it takes to be there in time
        let stiffness = 10.0 / duration.as_secs_f32();
        let spring = Spring {
            stiffness: stiffness * stiffness,
            damping: 2.0 * stiffness,
        };
        let speed = self.at(now).1;
        self.go(target, duration, now, Curve::Spring { speed, spring });
    }

    /// Moves to `target` like `spring`, which can swing past it. The speed it already has carries over.
    ///
    /// It takes as long as the spring needs to stand still, however far it is. One that would never do
    /// that, such as without damping, goes there at once.
    pub fn swing_to(&mut self, target: f32, spring: Spring, now: Instant) {
        // It is on this way already. Starting again would only make it last longer.
        let same = matches!(self.curve, Curve::Spring { spring: old, .. } if old == spring);
        if same && target == self.to && self.is_moving(now) {
            return;
        }
        let speed = self.at(now).1;
        self.go(
            target,
            spring.duration(),
            now,
            Curve::Spring { speed, spring },
        );
    }

    /// Adds `speed` to the speed it has, in units per second, and lets `spring` bring it back to its
    /// target. Something that stands still wobbles, and something on its way gets there with a swing.
    pub fn kick(&mut self, speed: f32, spring: Spring, now: Instant) {
        let speed = self.at(now).1 + speed;
        self.go(
            self.to,
            spring.duration(),
            now,
            Curve::Spring { speed, spring },
        );
    }

    fn go(&mut self, target: f32, duration: Duration, now: Instant, curve: Curve) {
        let there = self.value(now) == target;
        if there && !matches!(curve, Curve::Spring { speed, .. } if speed != 0.0) {
            // nothing to draw
            *self = Self::new(target);
            return;
        }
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

    /// How fast the value changes, in units per second. For something that stretches or blurs on its way.
    /// 0 before the time it starts.
    pub fn speed(&self, now: Instant) -> f32 {
        if self.start.is_some_and(|start| now < start) {
            return 0.0;
        }
        self.at(now).1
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
            Curve::Spring { speed, spring } => spring.at(way, speed, elapsed),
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

impl Spring {
    /// The same way in less time: twice as fast for a `factor` of 2, slower below 1. Give a kick that
    /// much more speed too, or it does not go as far as before.
    ///
    /// For an app with a setting for the speed of all its animations.
    pub fn faster(self, factor: f32) -> Self {
        Self {
            stiffness: self.stiffness * factor * factor,
            damping: self.damping * factor,
        }
    }

    /// Half the damping, and how fast it swings. The second is less than 0 when it does not swing at all,
    /// and then says how much slower it gets there.
    fn rates(self) -> (f64, f64) {
        let slow = f64::from(self.damping) / 2.0;
        let swing = f64::from(self.stiffness) - slow * slow;
        (slow, swing.signum() * swing.abs().sqrt())
    }

    /// How far it is from the target and how fast, after `time` seconds. `way` and `speed` are the same
    /// at the start.
    fn at(self, way: f32, speed: f32, time: f32) -> (f32, f32) {
        let (way, speed, time) = (f64::from(way), f64::from(speed), f64::from(time));
        let (slow, swing) = self.rates();
        let turn = swing.abs() * time;
        // How much is left of the way, and of a push. The first case is what the other two become when
        // the spring is right between them, where they would divide by 0.
        let (way_left, push_left) = if turn < 1e-4 {
            let decay = (-slow * time).exp();
            (decay, decay * time)
        } else if swing > 0.0 {
            let decay = (-slow * time).exp();
            (decay * turn.cos(), decay * turn.sin() / swing)
        } else {
            let late = (turn - slow * time).exp();
            let early = (-turn - slow * time).exp();
            ((late + early) / 2.0, (late - early) / 2.0 / -swing)
        };
        let push = speed + slow * way;
        let pull = slow * speed + f64::from(self.stiffness) * way;
        (
            (way * way_left + push * push_left) as f32,
            (speed * way_left - pull * push_left) as f32,
        )
    }

    /// Until less than `LEFT` of the way is left.
    fn duration(self) -> Duration {
        let (slow, swing) = self.rates();
        if !swing.is_finite() {
            return Duration::ZERO;
        }
        let rate = if swing < 0.0 { slow + swing } else { slow };
        // The way left is less than (1 + extra) * exp(-rate * time). It depends on the time, so go closer
        // step by step.
        let limit = slow / swing.abs() * if swing < 0.0 { 0.5 } else { 1.0 };
        let mut time = 0.0;
        for _ in 0..8 {
            let extra = limit.min(slow * time);
            time = ((1.0 + extra) / LEFT).ln() / rate;
        }
        // one that never stands still has no such time
        Duration::try_from_secs_f64(time).unwrap_or(Duration::ZERO)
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

    const fn spring(stiffness: f32, damping: f32) -> Spring {
        Spring { stiffness, damping }
    }

    /// Swings long, swings a little, just does not swing, and far from it.
    const SPRINGS: [Spring; 6] = [
        spring(430.0, 8.5),
        spring(46.0, 13.0),
        spring(90.0, 18.9),
        spring(100.0, 20.0),
        spring(90.0, 19.1),
        spring(60.0, 40.0),
    ];

    #[test]
    fn a_swing_is_what_many_tiny_steps_give() {
        let start = Instant::now();
        for spring in SPRINGS {
            let mut motion = Motion::new(20.0);
            // some speed at the start: 3 * 80 / 0.2 s = 1200 per second
            motion.ease_to(100.0, ms(200), start);
            motion.swing_to(50.0, spring, start);
            let (mut value, mut speed) = (20.0_f64, 1200.0_f64);
            let step = 1e-6;
            for at in 1..=900 {
                for _ in 0..1000 {
                    let pull = f64::from(spring.stiffness) * (50.0 - value);
                    speed += (pull - f64::from(spring.damping) * speed) * step;
                    value += speed * step;
                }
                let (seen, seen_speed) = motion.at(start + ms(at));
                let off = (f64::from(seen) - value).abs();
                let speed_off = (f64::from(seen_speed) - speed).abs();
                let ended = !motion.is_moving(start + ms(at));
                assert!(
                    off < if ended { 0.2 } else { 0.01 },
                    "{spring:?} {at}: {off}"
                );
                assert!(ended || speed_off < 0.2, "{spring:?} {at}: {speed_off}");
            }
        }
    }

    #[test]
    fn a_loose_spring_swings_past_the_target() {
        let start = Instant::now();
        let mut motion = Motion::new(0.0);
        motion.swing_to(100.0, spring(430.0, 8.5), start);
        let values: Vec<f32> = (0..1700).map(|at| motion.value(start + ms(at))).collect();
        let highest = values.iter().copied().fold(0.0, f32::max);
        // exp(-pi * 4.25 / 20.3) of the way too far
        assert!((highest - 151.8).abs() < 0.1, "{highest}");
        let turns = values
            .windows(2)
            .filter(|two| (two[0] > 100.0) != (two[1] > 100.0));
        assert!(turns.count() > 8);
    }

    #[test]
    fn a_swing_ends_when_nothing_shows_any_more() {
        let start = Instant::now();
        for spring in SPRINGS {
            let mut motion = Motion::new(0.0);
            motion.swing_to(1000.0, spring, start);
            let end = (0..).find(|&at| !motion.is_moving(start + ms(at))).unwrap();
            let left = |at| (motion.value(start + ms(at)) - 1000.0).abs();
            assert_eq!(left(end), 0.0);
            assert!(left(end - 1) < 0.55, "{spring:?} {}", left(end - 1));
            // and not much later than that
            let shows = (end * 3 / 5..end * 4 / 5).any(|at| left(at) > 1.0);
            assert!(shows, "{spring:?} {end}");
        }
    }

    #[test]
    fn a_swing_keeps_the_speed_when_the_target_changes() {
        let start = Instant::now();
        for spring in SPRINGS {
            let mut motion = Motion::new(0.0);
            motion.swing_to(1000.0, spring, start);
            let turn = start + ms(70);
            let before = motion.at(turn);
            motion.swing_to(-200.0, SPRINGS[0], turn);
            let after = motion.at(turn);
            assert!((before.0 - after.0).abs() < 0.01, "{before:?} {after:?}");
            assert!((before.1 - after.1).abs() < 0.1, "{before:?} {after:?}");
        }
    }

    #[test]
    fn a_spring_that_would_never_stop_goes_there_at_once() {
        let now = Instant::now();
        for (stiffness, damping) in [
            (100.0, 0.0),
            (100.0, -1.0),
            (0.0, 5.0),
            (0.0, 0.0),
            (-9.0, 5.0),
            (f32::NAN, 5.0),
            (100.0, f32::NAN),
            (f32::INFINITY, 5.0),
            (100.0, f32::INFINITY),
            (1e-30, 1e30),
        ] {
            let mut motion = Motion::new(0.0);
            motion.swing_to(5.0, spring(stiffness, damping), now);
            assert_eq!(motion.value(now), 5.0, "{stiffness} {damping}");
            assert!(!motion.is_moving(now), "{stiffness} {damping}");
        }
    }

    #[test]
    fn a_kick_changes_only_the_speed() {
        let start = Instant::now();
        for spring in SPRINGS {
            let mut motion = Motion::new(0.0);
            motion.swing_to(100.0, SPRINGS[1], start);
            for at in [50, 90] {
                let now = start + ms(at);
                let before = motion.at(now);
                motion.kick(-260.0, spring, now);
                let after = motion.at(now);
                assert!((after.0 - before.0).abs() < 0.001, "{before:?} {after:?}");
                assert!(
                    (after.1 - before.1 + 260.0).abs() < 0.01,
                    "{before:?} {after:?}"
                );
            }
            assert_eq!(motion.value(start + ms(9_000)), 100.0);
        }
    }

    #[test]
    fn a_kick_makes_a_resting_number_wobble() {
        let start = Instant::now();
        let mut motion = Motion::new(7.0);
        motion.kick(-260.0, spring(430.0, 8.5), start);
        assert!(motion.is_moving(start));
        let values: Vec<f32> = (0..1700).map(|at| motion.value(start + ms(at))).collect();
        let lowest = values.iter().copied().fold(f32::MAX, f32::min);
        let highest = values.iter().copied().fold(f32::MIN, f32::max);
        // first the way of the kick, then a smaller swing back
        assert!((-3.0..-1.0).contains(&lowest), "{lowest}");
        assert!((10.0..13.0).contains(&highest), "{highest}");
        // ln(1.2 * 2000) / 4.25 = 1.83 s
        assert!(motion.is_moving(start + ms(1800)));
        assert!(!motion.is_moving(start + ms(1860)));
        assert_eq!(motion.value(start + ms(1860)), 7.0);
    }

    #[test]
    fn a_kick_does_nothing_without_a_spring_that_stops() {
        let now = Instant::now();
        let mut motion = Motion::new(7.0);
        motion.kick(50.0, spring(100.0, 0.0), now);
        assert_eq!(motion.value(now + ms(5)), 7.0);
        assert!(!motion.is_moving(now));
    }

    #[test]
    fn a_faster_spring_takes_the_same_way() {
        let start = Instant::now();
        for spring in SPRINGS {
            for factor in [0.5, 1.4, 1.85, 2.4] {
                let mut usual = Motion::new(0.0);
                usual.swing_to(100.0, spring, start);
                usual.kick(-400.0, spring, start);
                let mut fast = Motion::new(0.0);
                fast.swing_to(100.0, spring.faster(factor), start);
                fast.kick(-400.0 * factor, spring.faster(factor), start);
                for at in (0..2_000).step_by(7) {
                    let time = Duration::from_millis(at);
                    let a = usual.value(start + time);
                    let b = fast.value(start + time.div_f32(factor));
                    assert!((a - b).abs() < 0.1, "{spring:?} {factor} {at}: {a} {b}");
                }
            }
        }
    }

    #[test]
    fn a_factor_that_makes_no_sense_goes_there_at_once() {
        let now = Instant::now();
        for factor in [0.0, -2.0, f32::NAN, f32::INFINITY] {
            let mut motion = Motion::new(0.0);
            motion.swing_to(5.0, SPRINGS[0].faster(factor), now);
            assert_eq!(motion.value(now), 5.0, "{factor}");
            assert!(!motion.is_moving(now), "{factor}");
        }
    }

    #[test]
    fn a_number_that_is_already_there_does_not_move() {
        let now = Instant::now();
        let ways: [fn(&mut Motion, Instant); 4] = [
            |motion, now| motion.ease_to(3.0, ms(200), now),
            |motion, now| motion.spring_to(3.0, ms(200), now),
            |motion, now| motion.swing_to(3.0, SPRINGS[0], now),
            |motion, now| motion.kick(0.0, SPRINGS[0], now),
        ];
        for (index, way) in ways.iter().enumerate() {
            let mut motion = Motion::new(3.0);
            way(&mut motion, now);
            assert!(!motion.is_moving(now), "{index}");
            assert_eq!(motion.value(now), 3.0);
        }
        // but it does when it only passes by
        let mut motion = Motion::new(3.0);
        motion.kick(50.0, SPRINGS[0], now);
        assert!(motion.is_moving(now));
    }

    #[test]
    fn asking_for_the_same_swing_again_changes_nothing() {
        let start = Instant::now();
        let mut once = Motion::new(0.0);
        once.swing_to(100.0, SPRINGS[0], start);
        // as for every message of a mouse that moves
        let mut often = once;
        for at in (0..1_500).step_by(10) {
            often.swing_to(100.0, SPRINGS[0], start + ms(at));
        }
        for at in 0..2_000 {
            let now = start + ms(at);
            assert_eq!(often.value(now), once.value(now), "{at}");
            assert_eq!(often.is_moving(now), once.is_moving(now), "{at}");
        }
        // another spring does change it
        often.swing_to(100.0, SPRINGS[5], start + ms(100));
        assert_ne!(often.value(start + ms(200)), once.value(start + ms(200)));
    }

    #[test]
    fn the_speed_is_how_fast_the_value_changes() {
        let start = Instant::now();
        let mut eased = Motion::new(0.0);
        eased.ease_to(100.0, ms(400), start);
        let mut swung = Motion::new(0.0);
        swung.swing_to(100.0, SPRINGS[0], start);
        for motion in [eased, swung] {
            for at in [5, 60, 170, 333] {
                let (before, after) = (start + ms(at - 1), start + ms(at + 1));
                let change = (motion.value(after) - motion.value(before)) / 0.002;
                let speed = motion.speed(start + ms(at));
                assert!((speed - change).abs() < 2.0, "{at}: {speed} {change}");
            }
            assert_eq!(motion.speed(start + ms(5_000)), 0.0);
        }
        assert_eq!(Motion::new(7.0).speed(start), 0.0);
    }

    #[test]
    fn there_is_no_speed_before_the_start() {
        let start = Instant::now() + ms(100);
        let mut motion = Motion::new(0.0);
        motion.ease_to(100.0, ms(400), start);
        assert_eq!(motion.speed(start - ms(1)), 0.0);
        assert!(motion.speed(start) > 0.0);
    }
}
