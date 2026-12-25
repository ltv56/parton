//! For tests with real windows.

use std::sync::OnceLock;

use windows::Win32::Foundation::GENERIC_ALL;
use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, HDESK, SetThreadDesktop};
use windows::core::HSTRING;

/// A desktop of its own for all tests here. On the one of the user a window that takes the focus would
/// take the keyboard away from the window that the user works in.
pub fn own_desktop() {
    static DESKTOP: OnceLock<isize> = OnceLock::new();
    let desktop = DESKTOP.get_or_init(|| {
        let name = HSTRING::from(format!("parton-test-{}", std::process::id()));
        let all = GENERIC_ALL.0;
        // SAFETY: the name outlives the call. The desktop goes away with the process.
        let made = unsafe { CreateDesktopW(&name, None, None, Default::default(), all, None) };
        made.unwrap().0 as isize
    });
    unsafe { SetThreadDesktop(HDESK(*desktop as _)) }.unwrap();
}
