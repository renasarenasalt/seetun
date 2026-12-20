//! Only one player runs at a time: a named mutex tells a second launch to exit.

use windows::core::w;
use windows::Win32::Foundation::{GetLastError, HANDLE, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;

/// Keeps the mutex alive for as long as the process runs.
pub struct Guard(#[allow(dead_code)] HANDLE);

/// `None` when another player is already running.
pub fn acquire() -> Option<Guard> {
    unsafe {
        let mutex = CreateMutexW(None, true, w!("Local\\SeetunLiveSingleInstance")).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return None;
        }
        Some(Guard(mutex))
    }
}
