//! Everything that differs between operating systems.
//!
//! To support a new system, add a module with the same functions and select it
//! below.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::{
    already_running, current_wallpaper, monitors, open_background_settings, pick_folder, set_live_startup,
    set_slideshow, set_startup, set_wallpaper, trim_memory,
};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use self::linux::{
    already_running, monitors, open_background_settings, pick_folder, set_slideshow, set_startup, set_wallpaper,
    trim_memory,
};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub mod macos_window;
#[cfg(target_os = "macos")]
pub use self::macos::{
    already_running, current_wallpaper, monitors, open_background_settings, pick_folder, resume_slideshow,
    set_slideshow, set_slideshow_minutes, set_startup, set_wallpaper, slideshow_minutes, stop_slideshow, trim_memory,
};

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod unsupported;
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub use unsupported::{
    already_running, monitors, open_background_settings, pick_folder, set_slideshow, set_startup, set_wallpaper,
    trim_memory,
};

use anyhow::Result;

/// Asks for one or more video files. Empty when the dialog is closed or no
/// dialog tool exists on this system.
pub fn pick_videos() -> Vec<std::path::PathBuf> {
    use std::process::Command;
    #[cfg(windows)]
    let output = {
        use std::os::windows::process::CommandExt;
        let script = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Multiselect = $true; $d.Filter = 'Videos|*.mp4;*.m4v;*.mov;*.webm;*.mkv;*.avi;*.wmv;*.gif|All files|*.*'; if ($d.ShowDialog() -eq 'OK') { $d.FileNames -join \"`n\" }";
        Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", script])
            .creation_flags(0x0800_0000)
            .output()
    };
    #[cfg(target_os = "macos")]
    let output = Command::new("osascript")
        .args(["-e", "set f to choose file with multiple selections allowed\nset out to \"\"\nrepeat with i in f\nset out to out & POSIX path of i & linefeed\nend repeat\nout"])
        .output();
    #[cfg(all(unix, not(target_os = "macos")))]
    let output = Command::new("zenity")
        .args([
            "--file-selection",
            "--multiple",
            "--separator=\n",
            "--title=Choose videos",
        ])
        .output()
        .or_else(|_| {
            Command::new("kdialog")
                .args(["--getopenfilename", ".", "--multiple", "--separate-output"])
                .output()
        });
    #[cfg(not(any(windows, unix)))]
    let output: std::io::Result<std::process::Output> = Err(std::io::ErrorKind::Unsupported.into());
    let Ok(output) = output else { return Vec::new() };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(std::path::PathBuf::from)
        .collect()
}

/// How the interface names things on this system.
pub struct Names {
    /// The system, as in "Set as Windows wallpaper folder".
    pub os: &'static str,
    /// The file manager.
    pub files: &'static str,
    /// Settings title for opening the app at login.
    pub startup: &'static str,
    /// Whether a folder can be set as the wallpaper slideshow by Seetun.
    pub slideshow: bool,
    /// The button that opens the system's wallpaper settings.
    pub settings: &'static str,
    /// What to do there to use the Library folder.
    pub settings_hint: &'static str,
}

#[cfg(windows)]
pub const NAMES: Names = Names {
    os: "Windows",
    files: "Explorer",
    startup: "Start with Windows",
    slideshow: true,
    settings: "Open Windows background settings",
    settings_hint: "Choose Slideshow, then browse to this folder",
};
#[cfg(target_os = "macos")]
pub const NAMES: Names = Names {
    os: "macOS",
    files: "Finder",
    startup: "Open at login",
    slideshow: true,
    settings: "Open Wallpaper settings",
    settings_hint: "Choose Add Folder, then pick this folder",
};
#[cfg(not(any(windows, target_os = "macos")))]
pub const NAMES: Names = Names {
    os: "Linux",
    files: "the file manager",
    startup: "Open at login",
    slideshow: false,
    settings: "Open background settings",
    settings_hint: "Pick this folder as the wallpaper source",
};

/// Seetun runs the slideshow itself only on macOS; elsewhere the system does.
#[cfg(not(target_os = "macos"))]
pub fn slideshow_minutes() -> u64 {
    30
}

#[cfg(not(target_os = "macos"))]
pub fn set_slideshow_minutes(_minutes: u64) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn stop_slideshow() {}

/// Puts text on the clipboard.
pub fn copy_text(text: &str) -> Result<()> {
    arboard::Clipboard::new()?.set_text(text)?;
    Ok(())
}

/// A connected screen.
#[derive(Debug, Clone)]
pub struct Monitor {
    /// Identifier understood by the operating system.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub id: String,
    pub width: u32,
    pub height: u32,
}

/// The picture a monitor shows now. Known on Windows and macOS.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn current_wallpaper(_monitor: &Monitor) -> Option<std::path::PathBuf> {
    None
}

/// Only Windows has a live wallpaper player so far.
#[cfg(not(windows))]
pub fn set_live_startup(_on: bool) -> Result<()> {
    Ok(())
}
