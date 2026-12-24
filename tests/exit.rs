use std::cell::RefCell;
use std::process::{Command, exit};
use std::time::{Duration, Instant};
use std::{env, thread};

use parton::Surface;

const CHILD: &str = "PARTON_EXIT_TEST_CHILD";
/// Not 0, which a child that ran no test would also return.
const DONE: i32 = 42;

thread_local! {
    static HELD: RefCell<Option<Surface>> = const { RefCell::new(None) };
}

/// Runs itself again as a child process and looks at how that one exits.
#[test]
fn a_surface_in_a_thread_local_does_not_crash_the_exit() {
    if env::var_os(CHILD).is_some() {
        HELD.set(Some(Surface::new(96.0).unwrap()));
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
