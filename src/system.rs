use std::time::{Duration, Instant};

use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows_core::BOOL;

use crate::{Motion, Spring};

/// Whether the user leaves "Animation effects" on in the settings of Windows. [`Motion`] asks for it by
/// itself, so this is for what an app moves without one.
///
/// Ask again for every move, or after `WM_SETTINGCHANGE`: the user can change it at any time. It is
/// `true` when Windows does not answer.
pub fn animations_enabled() -> bool {
    #[cfg(test)]
    if let Some(enabled) = tests::ENABLED.get() {
        return enabled;
    }
    let mut enabled = BOOL::from(true);
    // SAFETY: Windows writes one `BOOL` for this setting, and `enabled` outlives the call.
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    asked.is_err() || enabled.as_bool()
}

// The numbers of a move are in `motion`, which knows nothing of Windows.
impl Motion {
    /// Moves from the current value to `target`: fast at first, then slower. A `duration` of zero
    /// goes there at once.
    pub fn ease_to(&mut self, target: f32, duration: Duration, now: Instant) {
        if animations_enabled() {
            self.ease(target, duration, now);
        } else {
            *self = Self::new(target);
        }
    }

    /// Moves to `target` like a damped spring. The speed it already has carries over, so changing
    /// the target halfway does not jerk. From a standstill it starts slowly and does not go too
    /// far. When it comes in fast it can go past the target once, so clamp a value with a limit.
    pub fn spring_to(&mut self, target: f32, duration: Duration, now: Instant) {
        if animations_enabled() {
            self.spring(target, duration, now);
        } else {
            *self = Self::new(target);
        }
    }

    /// Moves to `target` like `spring`, which can swing past it. The speed it already has carries over.
    ///
    /// It takes as long as the spring needs to stand still, however far it is. One that would never do
    /// that, such as without damping, goes there at once.
    pub fn swing_to(&mut self, target: f32, spring: Spring, now: Instant) {
        if animations_enabled() {
            self.swing(target, spring, now);
        } else {
            *self = Self::new(target);
        }
    }

    /// Adds `speed` to the speed it has, in units per second, and lets `spring` bring it back to its
    /// target. Something that stands still wobbles, and something on its way gets there with a swing.
    pub fn kick(&mut self, speed: f32, spring: Spring, now: Instant) {
        if animations_enabled() {
            self.push(speed, spring, now);
        } else {
            self.rest();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    use crate::{Motion, Spring};

    thread_local! {
        /// What the user chose, for a test. The real setting is for all programs.
        pub(super) static ENABLED: Cell<Option<bool>> = const { Cell::new(None) };
    }

    const SPRING: Spring = Spring {
        stiffness: 400.0,
        damping: 10.0,
    };
    const LONG: Duration = Duration::from_millis(200);

    type Move = fn(&mut Motion, Instant);
    const MOVES: [Move; 4] = [
        |motion, now| motion.ease_to(5.0, LONG, now),
        |motion, now| motion.spring_to(5.0, LONG, now),
        |motion, now| motion.swing_to(5.0, SPRING, now),
        |motion, now| motion.kick(300.0, SPRING, now),
    ];

    #[test]
    fn without_animations_all_goes_there_at_once() {
        let start = Instant::now();
        for (at, go) in MOVES.into_iter().enumerate() {
            // from a standstill, and in the middle of another move
            for middle in [false, true] {
                let mut motion = Motion::new(5.0);
                if middle {
                    ENABLED.set(Some(true));
                    motion = Motion::new(0.0);
                    motion.swing_to(5.0, SPRING, start);
                }
                let now = start + LONG / 4;
                ENABLED.set(Some(false));
                go(&mut motion, now);
                assert_eq!(motion.value(now), 5.0, "move {at}");
                assert!(!motion.is_moving(now), "move {at}");
                assert_eq!(motion.speed(now), 0.0, "move {at}");
            }
        }
    }

    #[test]
    fn with_animations_it_takes_time() {
        ENABLED.set(Some(true));
        let now = Instant::now();
        for (at, go) in MOVES.into_iter().enumerate() {
            let mut motion = Motion::new(0.0);
            go(&mut motion, now);
            assert!(motion.is_moving(now), "move {at}");
        }
    }
}
