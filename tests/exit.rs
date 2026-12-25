use std::cell::RefCell;
use std::process::{Command, exit};
use std::time::{Duration, Instant};
use std::{env, thread};

use parton::{EffectSurface, FrameTimer, Surface};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::w;

const CHILD: &str = "PARTON_EXIT_TEST_CHILD";
/// Not 0, which a child that ran no test would also return.
const DONE: i32 = 42;

thread_local! {
    static HELD: RefCell<Option<(Surface, EffectSurface, FrameTimer)>> = const { RefCell::new(None) };
}

/// One that has drawn, so its worker threads have started.
/// Leaves the whole frame transparent.
const NOTHING: &str = "float soft(float2 p, uint shapes) { return 0; }
    float4 effect(float2 p, uint shapes, float layer) { return 0; }";

fn effect_surface() -> EffectSurface {
    let style = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW;
    let (class, title) = (w!("Static"), w!(""));
    let hwnd = unsafe {
        CreateWindowExW(
            style, class, title, WS_POPUP, 0, 0, 40, 30, None, None, None, None,
        )
    };
    let effect = parton_shader::compile(NOTHING, "test");
    let effect = effect.unwrap();
    let surface = EffectSurface::new(hwnd.unwrap().0, 96.0, &effect).unwrap();
    surface.draw((40, 30), &[], &[], |_| Ok(())).unwrap();
    surface
}

/// Runs itself again as a child process and looks at how that one exits.
#[test]
fn a_surface_in_a_thread_local_does_not_crash_the_exit() {
    if env::var_os(CHILD).is_some() {
        HELD.set(Some((
            Surface::new(96.0).unwrap(),
            effect_surface(),
            FrameTimer::new().unwrap(),
        )));
        exit(DONE);
    }

    let mut child = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "a_surface_in_a_thread_local_does_not_crash_the_exit",
        ])
        .env(CHILD, "1")
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("the child did not exit");
        }
        thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(status.code(), Some(DONE), "{status}");
}
