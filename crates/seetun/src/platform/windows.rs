//! Windows, using the IDesktopWallpaper interface, which works per monitor.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::Shell::{
    DesktopWallpaper, FileOpenDialog, IDesktopWallpaper, IFileOpenDialog, IShellItem, IShellItemArray,
    SHCreateItemFromParsingName, SHCreateShellItemArrayFromShellItem, DSO_SHUFFLEIMAGES, FOS_FORCEFILESYSTEM,
    FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
};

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

/// The picture Windows shows on one monitor, if it is a file.
pub fn current_wallpaper(monitor: &Monitor) -> Option<PathBuf> {
    let desktop = desktop().ok()?;
    let id = HSTRING::from(monitor.id.as_str());
    // SAFETY: `id` outlives the call; the returned string is freed by `take_string`.
    let path = unsafe { take_string(desktop.GetWallpaper(PCWSTR(id.as_ptr())).ok()?) };
    (!path.is_empty()).then(|| PathBuf::from(path))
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

/// Makes Windows rotate through the images of a folder, every 30 minutes.
pub fn set_slideshow(folder: &Path) -> Result<()> {
    let desktop = desktop()?;
    let path = HSTRING::from(folder.as_os_str());
    // SAFETY: `path` outlives the calls that read it.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&path, None)?;
        let items: IShellItemArray = SHCreateShellItemArrayFromShellItem(&item)?;
        desktop
            .SetSlideshow(&items)
            .context("Windows refused the slideshow folder")?;
        desktop.SetSlideshowOptions(DSO_SHUFFLEIMAGES, 30 * 60 * 1000)?;
    }
    Ok(())
}

pub fn open_background_settings() -> Result<()> {
    open::that_detached("ms-settings:personalization-background")?;
    Ok(())
}

/// Adds or removes Seetun from the programs that start with the user's session.
pub fn set_startup(on: bool) -> Result<()> {
    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new("reg");
    if on {
        let program = std::env::current_exe()?;
        let quoted = format!("\"{}\"", program.display());
        command.args(["add", KEY, "/v", "Seetun", "/t", "REG_SZ", "/d", &quoted, "/f"]);
    } else {
        command.args(["delete", KEY, "/v", "Seetun", "/f"]);
    }
    let status = command.creation_flags(NO_WINDOW).status()?;
    // Removing a value that is not there is not a problem.
    if on && !status.success() {
        bail!("Windows did not accept the startup entry");
    }
    Ok(())
}

/// Starts the live wallpaper player (`seetun-live.exe --headless`) with Windows,
/// or stops doing so. Does nothing when the player is not installed.
pub fn set_live_startup(on: bool) -> Result<()> {
    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new("reg");
    if on {
        let player = std::env::current_exe()?.with_file_name("seetun-live.exe");
        if !player.exists() {
            return Ok(());
        }
        let quoted = format!("\"{}\" --headless", player.display());
        command.args(["add", KEY, "/v", "SeetunLive", "/t", "REG_SZ", "/d", &quoted, "/f"]);
    } else {
        command.args(["delete", KEY, "/v", "SeetunLive", "/f"]);
    }
    let status = command.creation_flags(NO_WINDOW).status()?;
    if on && !status.success() {
        bail!("Windows did not accept the startup entry of the live player");
    }
    Ok(())
}

/// Asks the user for a folder. `None` when the dialog is closed.
pub fn pick_folder() -> Option<PathBuf> {
    // SAFETY: COM calls on the interface thread, initialized by `desktop`.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        let options = dialog.GetOptions().ok()?;
        dialog
            .SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .ok()?;
        dialog.Show(None).ok()?;
        let item = dialog.GetResult().ok()?;
        let path = take_string(item.GetDisplayName(SIGDN_FILESYSPATH).ok()?);
        (!path.is_empty()).then(|| PathBuf::from(path))
    }
}

/// True when another Seetun is already running. That one is brought to the
/// front, so that opening the app twice never makes a second window.
pub fn already_running() -> bool {
    // The mutex lives until the process ends, so it is never closed.
    let created = unsafe { CreateMutexW(None, false, w!("Local\\SeetunSingleInstance")) };
    let exists = created.is_ok() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if !exists {
        return false;
    }
    if let Ok(window) = unsafe { FindWindowW(PCWSTR::null(), w!("Seetun")) } {
        unsafe {
            let _ = ShowWindow(
                window,
                if IsIconic(window).as_bool() {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            let _ = SetForegroundWindow(window);
        }
    }
    true
}

/// Gives the memory that the program is not using back to Windows. What is
/// needed again comes back by itself.
pub fn trim_memory() {
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}
