//! Windows, using the IDesktopWallpaper interface, which works per monitor.

use std::path::Path;

use anyhow::{Context, Result};
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper};

use super::Monitor;

fn desktop() -> Result<IDesktopWallpaper> {
    // SAFETY: plain COM setup. Calling CoInitializeEx again on the same thread is
    // harmless, so its result is ignored.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL).context("Windows did not give access to the desktop")
    }
}

/// Takes ownership of a string allocated by Windows.
unsafe fn take_string(value: PWSTR) -> String {
    let text = value.to_string().unwrap_or_default();
    CoTaskMemFree(Some(value.0 as *const _));
    text
}

/// The connected monitors and their size in pixels.
pub fn monitors() -> Vec<Monitor> {
    let Ok(desktop) = desktop() else { return Vec::new() };
    // SAFETY: every pointer passed to Windows stays alive during the call.
    unsafe {
        let count = desktop.GetMonitorDevicePathCount().unwrap_or(0);
        (0..count)
            .filter_map(|index| {
                let id = take_string(desktop.GetMonitorDevicePathAt(index).ok()?);
                let id_wide = HSTRING::from(id.as_str());
                // Fails for monitors that are remembered but not connected.
                let rect = desktop.GetMonitorRECT(PCWSTR(id_wide.as_ptr())).ok()?;
                Some(Monitor {
                    id,
                    width: (rect.right - rect.left).unsigned_abs(),
                    height: (rect.bottom - rect.top).unsigned_abs(),
                })
            })
            .collect()
    }
}

/// Sets the wallpaper of one monitor, or of all of them when `monitor` is `None`.
pub fn set_wallpaper(image: &Path, monitor: Option<&Monitor>) -> Result<()> {
    let desktop = desktop()?;
    let path = HSTRING::from(image.as_os_str());
    let id = monitor.map(|m| HSTRING::from(m.id.as_str()));
    let id = id.as_ref().map_or(PCWSTR::null(), |id| PCWSTR(id.as_ptr()));
    // SAFETY: both strings live until the call returns. A null id means all monitors.
    unsafe {
        desktop
            .SetWallpaper(id, PCWSTR(path.as_ptr()))
            .context("Windows did not accept the wallpaper")
    }
}
