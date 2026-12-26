use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_FAILED};
use windows::Win32::Graphics::DirectComposition::{
    DCOMPOSITION_FRAME_STATISTICS, DCompositionCreateDevice, IDCompositionDevice,
};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, SetWaitableTimer,
    TIMER_ALL_ACCESS, WaitForSingleObject,
};
use windows_core::{Error, Result};

/// Tells an app when to draw the next frame while something moves.
///
/// The app waits for it in its own message loop, and only while it needs new frames. Nothing runs in
/// between. Needs Windows 10 version 1803.
///
/// It goes on when the screen is off. An app with an effect that never ends should stop it then:
/// `RegisterPowerSettingNotification` with `GUID_SESSION_DISPLAY_STATUS` tells when.
///
/// ```no_run
/// use parton::FrameTimer;
/// use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
/// use windows::Win32::UI::WindowsAndMessaging::{
///     DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
///     PeekMessageW, QS_ALLINPUT, WM_QUIT,
/// };
///
/// fn run(is_moving: impl Fn() -> bool, draw: impl Fn()) -> windows::core::Result<()> {
///     let timer = FrameTimer::new()?;
///     // The frame that the loop waits for. It stays when a message comes first.
///     let mut frame = None;
///     loop {
///         if is_moving() && frame.is_none() {
///             frame = Some(HANDLE(timer.next_frame()?));
///         }
///         let handles = frame.as_slice();
///         let woken = unsafe {
///             MsgWaitForMultipleObjectsEx(Some(handles), u32::MAX, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
///         };
///         if frame.is_some() && woken == WAIT_OBJECT_0 {
///             frame = None;
///             draw();
///         }
///         let mut message = MSG::default();
///         while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
///             if message.message == WM_QUIT {
///                 return Ok(());
///             }
///             unsafe { DispatchMessageW(&message) };
///         }
///     }
/// }
/// ```
pub struct FrameTimer {
    timer: HANDLE,
    /// Only tells when the frames are. `DwmGetCompositionTimingInfo` does not on Windows 11: its times
    /// stand still.
    compositor: IDCompositionDevice,
}

impl FrameTimer {
    pub fn new() -> Result<Self> {
        // SAFETY: no pointers.
        Self::with(unsafe { DCompositionCreateDevice(None)? })
    }

    pub(crate) fn with(compositor: IDCompositionDevice) -> Result<Self> {
        // SAFETY: no pointers. A timer in milliseconds would miss frames.
        let timer = unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )?
        };
        Ok(Self { timer, compositor })
    }

    /// Sets the timer to when Windows starts on its next picture of the screen, and returns the handle
    /// to wait for. What is drawn then has the most time to be ready for the picture after it.
    ///
    /// Call this once for each frame. It goes off once, and calling it again before that moves it back: a
    /// fast mouse sends enough messages to move it back forever. The handle belongs to the timer.
    pub fn next_frame(&self) -> Result<*mut c_void> {
        // A negative time counts from now, in units of 100 ns.
        self.set(-self.until_next_frame())?;
        Ok(self.timer.0)
    }

    /// When `next_frame` would be.
    pub(crate) fn next_time(&self) -> Instant {
        Instant::now() + Duration::from_nanos(self.until_next_frame().unsigned_abs() * 100)
    }

    /// Returns at once when it is later than `time`.
    pub(crate) fn wait_until(&self, time: Instant) -> Result<()> {
        let left = time.saturating_duration_since(Instant::now());
        if !left.is_zero() {
            self.set(-(left.as_nanos().div_ceil(100) as i64))?;
            // The longest frame takes a tenth of a second.
            // SAFETY: the timer is open.
            if unsafe { WaitForSingleObject(self.timer, 200) } == WAIT_FAILED {
                return Err(Error::from_thread());
            }
        }
        Ok(())
    }

    fn set(&self, due: i64) -> Result<()> {
        // SAFETY: `due` outlives the call, and the timer is open.
        unsafe { SetWaitableTimer(self.timer, &due, 0, None, None, false) }
    }

    /// In units of 100 ns.
    fn until_next_frame(&self) -> i64 {
        // SAFETY: no pointers.
        match unsafe { self.compositor.GetFrameStatistics() } {
            Ok(frames) => until_next(&frames),
            // Without a rhythm to follow, things still have to move.
            Err(_) => USUAL_PERIOD,
        }
    }
}

impl Drop for FrameTimer {
    fn drop(&mut self) {
        // SAFETY: the timer is open, and nobody else closes it.
        let _ = unsafe { CloseHandle(self.timer) };
    }
}

/// 60 frames per second.
const USUAL_PERIOD: i64 = 166_667;

/// Half a millisecond after the screen, so a timer that is a bit early does not hit the same frame
/// twice.
const AFTER: i64 = 5_000;

/// In units of 100 ns.
fn until_next(frames: &DCOMPOSITION_FRAME_STATISTICS) -> i64 {
    let second = frames.timeFrequency;
    let rate = frames.currentCompositionRate;
    let period = second
        .saturating_mul(rate.Denominator.into())
        .checked_div(rate.Numerator.into())
        .unwrap_or(0);
    // slower than 10 frames per second is no screen
    if period <= 0 || period > second / 10 {
        return USUAL_PERIOD;
    }
    let passed = frames.currentTime.wrapping_sub(frames.lastFrameTime);
    let left = period - passed.rem_euclid(period);
    // small enough now, so this fits
    left * 10_000_000 / second + AFTER
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use windows::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows::Win32::Graphics::Dxgi::Common::DXGI_RATIONAL;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::core::{s, w};

    /// 100 frames per second, on a clock of 1 MHz.
    fn frames(now: i64, last: i64) -> DCOMPOSITION_FRAME_STATISTICS {
        DCOMPOSITION_FRAME_STATISTICS {
            lastFrameTime: last,
            currentCompositionRate: DXGI_RATIONAL {
                Numerator: 200,
                Denominator: 2,
            },
            currentTime: now,
            timeFrequency: 1_000_000,
            nextEstimatedFrameTime: 0,
        }
    }

    #[test]
    fn the_next_frame_is_at_most_one_period_away() {
        let next = |now, last| until_next(&frames(now, last)) - AFTER;
        assert_eq!(next(2_000, 0), 80_000);
        assert_eq!(next(9_999, 0), 10);
        // right on a frame: the one after it
        assert_eq!(next(10_000, 0), 100_000);
        // the known frame can be long ago, or still to come
        assert_eq!(next(5_000_002_000, 0), 80_000);
        assert_eq!(next(2_000, 5_000_000_000), 80_000);
        assert_eq!(next(i64::MAX, i64::MIN), next(-1, 0));
    }

    #[test]
    fn a_rhythm_that_makes_no_sense_is_not_used() {
        for (count, seconds, frequency) in [
            (0, 1, 1_000_000),
            (0, 0, 1_000_000),
            (100, 0, 1_000_000),
            (9, 1, 1_000_000),
            (100, 1, 0),
            (100, 1, -1_000_000),
            (1, u32::MAX, i64::MAX),
        ] {
            let mut frames = frames(7, 3);
            frames.currentCompositionRate.Numerator = count;
            frames.currentCompositionRate.Denominator = seconds;
            frames.timeFrequency = frequency;
            assert_eq!(until_next(&frames), USUAL_PERIOD, "{count} {seconds}");
        }
    }

    #[test]
    fn it_goes_off_once_for_every_call() {
        let timer = FrameTimer::new().unwrap();
        let wait = |time| unsafe { WaitForSingleObject(timer.timer, time) };
        assert_eq!(wait(0), WAIT_TIMEOUT);
        for _ in 0..3 {
            assert_eq!(timer.next_frame().unwrap(), timer.timer.0);
            assert_eq!(wait(2_000), WAIT_OBJECT_0);
            assert_eq!(wait(50), WAIT_TIMEOUT);
        }
        // even the fastest screens take a while for 20 frames
        let start = Instant::now();
        for _ in 0..20 {
            timer.next_frame().unwrap();
            wait(2_000);
        }
        assert!(start.elapsed().as_millis() > 20);
        // the last call counts
        timer.next_frame().unwrap();
        timer.next_frame().unwrap();
        assert_eq!(wait(2_000), WAIT_OBJECT_0);
        assert_eq!(wait(50), WAIT_TIMEOUT);
    }

    #[test]
    fn a_dropped_timer_is_closed() {
        // Windows gives out the numbers of closed handles again. The other tests take some at the same time, so
        // one good round is enough. When none is closed, there is no good one.
        let mut rounds = (0..20).map(|_| {
            let handles = (0..100).map(|_| FrameTimer::new().unwrap().timer.0);
            handles.collect::<HashSet<_>>().len()
        });
        assert!(rounds.any(|numbers| numbers < 50));
    }

    /// Needs a real screen: `cargo test --lib -- --ignored`.
    #[test]
    #[ignore]
    fn it_follows_the_screen() {
        // The clock of Windows itself. Only Windows 11 has it, so it must not be linked.
        type WaitForClock = unsafe extern "system" fn(u32, *const HANDLE, u32) -> u32;
        let wait_for_clock: WaitForClock = unsafe {
            let library = LoadLibraryW(w!("dcomp.dll")).unwrap();
            let clock = GetProcAddress(library, s!("DCompositionWaitForCompositorClock"));
            std::mem::transmute(clock.expect("needs Windows 11"))
        };
        let timer = FrameTimer::new().unwrap();
        let frames = unsafe { timer.compositor.GetFrameStatistics().unwrap() };
        let rate = frames.currentCompositionRate;
        let period = 10_000_000 * i64::from(rate.Denominator) / i64::from(rate.Numerator);

        // Right after a frame there is almost a whole period left.
        let late: Vec<i64> = (0..200)
            .map(|_| {
                unsafe { wait_for_clock(0, std::ptr::null(), 1_000) };
                period + AFTER - timer.until_next_frame()
            })
            .collect();
        // from 0.1 ms before the clock to 1 ms after it
        let near = |late: &&i64| (**late + 1_000).rem_euclid(period) < 11_000;
        let near = late.iter().filter(near).count();
        // Any other rhythm would hit by chance in 36 of them, and a busy computer misses some.
        assert!(near >= 120, "{near} of 200, {period}: {late:?}");

        let start = Instant::now();
        for _ in 0..200 {
            timer.next_frame().unwrap();
            unsafe { WaitForSingleObject(timer.timer, 2_000) };
        }
        let took = start.elapsed().as_nanos() as f64 / 100.0 / period as f64;
        assert!(
            (190.0..260.0).contains(&took),
            "200 waits took {took} frames"
        );
    }
}
