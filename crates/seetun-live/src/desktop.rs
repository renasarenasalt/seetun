//! The window that shows the wallpaper: a child of the desktop's WorkerW window,
//! so that the desktop icons stay on top of it.

use anyhow::{bail, Context, Result};
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ScreenToClient,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, EnumWindows, FindWindowExW, FindWindowW, RegisterClassW, SendMessageTimeoutW,
    SetParent, SetWindowLongPtrW, SetWindowPos, GWL_STYLE, SMTO_NORMAL, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, WNDCLASSW, WS_CHILD, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
};

/// Windows creates the WorkerW window behind the icons when Progman gets this message.
const SPAWN_WORKERW: u32 = 0x052C;

/// The window that wallpapers are drawn in.
fn wallpaper_parent() -> Result<HWND> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), PCWSTR::null()).context("the desktop window was not found")?;
        let mut result = 0usize;
        let _ = SendMessageTimeoutW(
            progman,
            SPAWN_WORKERW,
            WPARAM(0xD),
            LPARAM(1),
            SMTO_NORMAL,
            1000,
            Some(&mut result),
        );
        // Windows 11 24H2 and later: WorkerW is a child of Progman.
        if let Ok(child) = FindWindowExW(Some(progman), None, w!("WorkerW"), PCWSTR::null()) {
            return Ok(child);
        }
        // Older versions: the WorkerW that follows the one holding the icons.
        let mut found = HWND::default();
        let _ = EnumWindows(Some(find_worker), LPARAM(&mut found as *mut HWND as isize));
        if found.0.is_null() {
            bail!("the desktop wallpaper window was not found");
        }
        Ok(found)
    }
}

unsafe extern "system" fn find_worker(window: HWND, data: LPARAM) -> BOOL {
    if FindWindowExW(Some(window), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok() {
        if let Ok(worker) = FindWindowExW(None, Some(window), w!("WorkerW"), PCWSTR::null()) {
            *(data.0 as *mut HWND) = worker;
        }
    }
    true.into()
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    DefWindowProcW(window, message, wparam, lparam)
}

/// Creates the wallpaper window over `area` (screen pixels).
pub fn wallpaper_window(area: RECT) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("SeetunLiveWallpaper");
        let window_class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // Registering twice fails harmlessly.
        RegisterClassW(&window_class);
        let width = area.right - area.left;
        let height = area.bottom - area.top;
        let window = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class,
            w!("Seetun Live"),
            WS_POPUP,
            0,
            0,
            width,
            height,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let parent = wallpaper_parent()?;
        SetParent(window, Some(parent))?;
        SetWindowLongPtrW(window, GWL_STYLE, (WS_CHILD | WS_VISIBLE).0 as isize);
        // Position inside the parent, which does not start at the screen's corner.
        let mut origin = POINT {
            x: area.left,
            y: area.top,
        };
        let _ = ScreenToClient(parent, &mut origin);
        SetWindowPos(
            window,
            None,
            origin.x,
            origin.y,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
        )?;
        Ok(window)
    }
}
