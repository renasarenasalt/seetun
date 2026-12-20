//! What the computer is doing, as far as the wallpaper cares.

use std::ffi::c_void;

use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONULL};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, IsIconic, IsWindowVisible, IsZoomed};

/// A full screen game, video or presentation is running.
pub fn fullscreen_app() -> bool {
    unsafe {
        match SHQueryUserNotificationState() {
            Ok(state) => state == QUNS_BUSY || state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE,
            Err(_) => false,
        }
    }
}

/// Windows' battery saver is on.
pub fn battery_saver() -> bool {
    unsafe {
        let mut status = SYSTEM_POWER_STATUS::default();
        GetSystemPowerStatus(&mut status).is_ok() && status.SystemStatusFlag == 1
    }
}

struct Search {
    target: RECT,
    found: bool,
}

unsafe extern "system" fn check(window: HWND, data: LPARAM) -> BOOL {
    let search = &mut *(data.0 as *mut Search);
    if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() || !IsZoomed(window).as_bool() {
        return true.into();
    }
    // Windows on other virtual desktops are cloaked.
    let mut cloaked = 0u32;
    let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut c_void, 4);
    if cloaked != 0 {
        return true.into();
    }
    let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONULL);
    if monitor.0.is_null() {
        return true.into();
    }
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(monitor, &mut info).as_bool() {
        let r = info.rcMonitor;
        let t = search.target;
        if r.left == t.left && r.top == t.top && r.right == t.right && r.bottom == t.bottom {
            search.found = true;
            return false.into();
        }
    }
    true.into()
}

/// A maximized window hides the wallpaper of the monitor that `target` describes.
pub fn maximized_on(target: RECT) -> bool {
    let mut search = Search { target, found: false };
    unsafe {
        let _ = EnumWindows(Some(check), LPARAM(&mut search as *mut Search as isize));
    }
    search.found
}
