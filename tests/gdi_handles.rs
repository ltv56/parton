//! The only test in this file: the handle count belongs to the whole process, so tests running next
//! to it would change the number.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use parton::{Frame, LayeredSurface};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Threading::{GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{Result, w};

fn gdi_handles() -> u32 {
    unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) }
}

#[test]
fn no_frame_leaves_gdi_handles_behind() {
    let surface = LayeredSurface::new(96.0).unwrap();
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            w!("Static"),
            w!(""),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            None,
            None,
        )
        .unwrap()
    };
    let draw = |hwnd, size, paint: fn(&Frame) -> Result<()>| {
        catch_unwind(AssertUnwindSafe(|| {
            surface.draw(hwnd, (0, 0), size, 255, paint)
        }))
    };
    let every_way_out = || {
        let good = draw(hwnd.0, (50, 50), |_| Ok(()));
        assert_eq!(good.unwrap(), Ok(()));
        let failed = draw(hwnd.0, (50, 50), |_| Err(E_FAIL.into()));
        assert!(failed.unwrap().is_err());
        let panicked = draw(hwnd.0, (50, 50), |_| resume_unwind(Box::new("on purpose")));
        assert!(panicked.is_err());
        let no_window = draw(std::ptr::null_mut(), (50, 50), |_| Ok(()));
        assert!(no_window.unwrap().is_err());
        let too_big = draw(hwnd.0, (i32::MAX as u32, i32::MAX as u32), |_| Ok(()));
        assert!(too_big.unwrap().is_err());
    };

    // Direct2D keeps a few handles of its own after the first frame
    every_way_out();
    let before = gdi_handles();
    assert_ne!(before, 0);
    for _ in 0..100 {
        every_way_out();
    }
    assert_eq!(gdi_handles(), before);
    let _ = unsafe { DestroyWindow(hwnd) };
}
