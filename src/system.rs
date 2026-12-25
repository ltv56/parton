use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows_core::BOOL;

/// Whether the user leaves "Animation effects" on in the settings of Windows. When it is off, give
/// [`Motion`](crate::Motion) a duration of zero.
///
/// Ask again for every move, or after `WM_SETTINGCHANGE`: the user can change it at any time. It is
/// `true` when Windows does not answer.
pub fn animations_enabled() -> bool {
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
