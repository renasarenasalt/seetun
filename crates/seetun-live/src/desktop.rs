//! The window that shows the wallpaper: a child of the desktop's WorkerW window,
//! so that the desktop icons stay on top of it.

use anyhow::{bail, Context, Result};
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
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

static PREVIEW_CLOSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

unsafe extern "system" fn preview_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::WM_CLOSE;
    if message == WM_CLOSE {
        // The player is dropped by the main loop, which owns it.
        PREVIEW_CLOSED.store(true, std::sync::atomic::Ordering::SeqCst);
        return LRESULT(0);
    }
    DefWindowProcW(window, message, wparam, lparam)
}

/// True once, after the user closed the preview window.
pub fn take_preview_closed() -> bool {
    PREVIEW_CLOSED.swap(false, std::sync::atomic::Ordering::SeqCst)
}

/// A normal window, `width` by `height` inside, in front of everything, for previews.
pub fn preview_window(width: i32, height: i32) -> Result<HWND> {
    use windows::Win32::UI::WindowsAndMessaging::{
        AdjustWindowRect, SetForegroundWindow, ShowWindow, CW_USEDEFAULT, SW_SHOW, WS_CAPTION, WS_EX_TOPMOST,
        WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
    };
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("SeetunLivePreview");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(preview_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        });
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut frame = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        AdjustWindowRect(&mut frame, style, false)?;
        PREVIEW_CLOSED.store(false, std::sync::atomic::Ordering::SeqCst);
        let window = CreateWindowExW(
            WS_EX_TOPMOST,
            class,
            w!("Seetun preview"),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            frame.right - frame.left,
            frame.bottom - frame.top,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        Ok(window)
    }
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
