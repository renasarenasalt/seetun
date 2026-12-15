//! Everything that differs between operating systems.
//!
//! To support a new system, add a module with the same two functions and select
//! it below.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::{monitors, set_wallpaper};

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub use unsupported::{monitors, set_wallpaper};

/// A connected screen.
#[derive(Debug, Clone)]
pub struct Monitor {
    /// Identifier understood by the operating system.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub id: String,
    pub width: u32,
    pub height: u32,
}
