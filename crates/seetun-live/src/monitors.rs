//! The connected monitors, with the same ids that Seetun uses.

use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper};

#[derive(Debug, Clone)]
pub struct Monitor {
    pub id: String,
    /// In screen pixels.
    pub rect: RECT,
}

unsafe fn take_string(value: PWSTR) -> String {
    let text = value.to_string().unwrap_or_default();
    CoTaskMemFree(Some(value.0 as *const _));
    text
}

pub fn list() -> Vec<Monitor> {
    unsafe {
        let Ok(desktop) = CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_ALL) else {
            return Vec::new();
        };
        let count = desktop.GetMonitorDevicePathCount().unwrap_or(0);
        (0..count)
            .filter_map(|index| {
                let id = take_string(desktop.GetMonitorDevicePathAt(index).ok()?);
                let wide = HSTRING::from(id.as_str());
                // Fails for monitors that are remembered but not connected.
                let rect = desktop.GetMonitorRECT(PCWSTR(wide.as_ptr())).ok()?;
                Some(Monitor { id, rect })
            })
            .collect()
    }
}
