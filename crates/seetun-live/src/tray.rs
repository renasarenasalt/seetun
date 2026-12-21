//! The tray icon and its menu. It lives on its own thread, so the menu never
//! stops the video; whatever it asks for goes to the main thread as a `Job`.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Mutex;

use anyhow::{Context, Result};
use seetun_core::live::{Request, Response};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW, GetCursorPos,
    GetMessageW, LoadIconW, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, TrackPopupMenu,
    TranslateMessage, IDI_APPLICATION, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, TPM_BOTTOMALIGN,
    TPM_RIGHTBUTTON, WM_APP, WM_COMMAND, WM_CONTEXTMENU, WM_DISPLAYCHANGE, WM_LBUTTONDBLCLK, WM_RBUTTONUP, WNDCLASSW,
    WS_EX_TOOLWINDOW, WS_POPUP,
};

pub struct Job {
    pub request: Request,
    pub reply: Option<Sender<Response>>,
}

const WM_TRAY: u32 = WM_APP + 1;
const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const FPS_CHOICES: [u32; 4] = [15, 24, 30, 60];
const ID_OPEN: usize = 1;
const ID_PAUSE: usize = 2;
const ID_NEXT: usize = 3;
const ID_QUIT: usize = 9;
const ID_FPS: usize = 100;

static QUEUE: Mutex<VecDeque<Job>> = Mutex::new(VecDeque::new());
static WAKE: AtomicIsize = AtomicIsize::new(0);
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static LOCKED: AtomicBool = AtomicBool::new(false);
static DISPLAY_CHANGED: AtomicBool = AtomicBool::new(false);
static MENU: Mutex<(bool, u32)> = Mutex::new((false, 30));

/// The event that wakes the main thread; wait for it next to the window messages.
pub fn wake_handle() -> HANDLE {
    HANDLE(WAKE.load(Ordering::SeqCst) as *mut _)
}

pub fn wake() {
    unsafe {
        let _ = SetEvent(wake_handle());
    }
}

pub fn push(job: Job) {
    QUEUE.lock().unwrap().push_back(job);
    wake();
}

pub fn take_jobs() -> Vec<Job> {
    QUEUE.lock().unwrap().drain(..).collect()
}

pub fn locked() -> bool {
    LOCKED.load(Ordering::SeqCst)
}

/// True once after the monitors changed or Explorer restarted.
pub fn take_display_changed() -> bool {
    DISPLAY_CHANGED.swap(false, Ordering::SeqCst)
}

/// What the menu shows: paused or not, and the frame rate that is checked.
pub fn set_menu_state(paused: bool, fps: u32) {
    *MENU.lock().unwrap() = (paused, fps);
}

/// Starts the tray thread; returns once the icon is in place.
pub fn start() -> Result<()> {
    let event = unsafe { CreateEventW(None, false, false, None)? };
    WAKE.store(event.0 as isize, Ordering::SeqCst);
    let (ready, started) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let outcome = unsafe { create_window() };
        let failed = outcome.is_err();
        let _ = ready.send(outcome.map(|_| ()).map_err(|e| format!("{e:#}")));
        if !failed {
            unsafe { run_messages() };
        }
    });
    started
        .recv()
        .context("the tray thread stopped")?
        .map_err(anyhow::Error::msg)
}

/// Takes the icon away; call before exiting.
pub fn remove_icon() {
    let window = WINDOW.load(Ordering::SeqCst);
    if window != 0 {
        unsafe {
            let data = icon_data(HWND(window as *mut _));
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        }
    }
}

#[allow(clippy::manual_dangling_ptr)] // MAKEINTRESOURCE(1): a resource id, not a pointer
unsafe fn icon_data(window: HWND) -> NOTIFYICONDATAW {
    let instance = GetModuleHandleW(None).unwrap_or_default();
    let icon = LoadIconW(Some(instance.into()), PCWSTR(1usize as *const u16))
        .or_else(|_| LoadIconW(None, IDI_APPLICATION))
        .unwrap_or_default();
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: icon,
        ..Default::default()
    };
    for (slot, unit) in data.szTip.iter_mut().zip("Seetun Live Wallpaper".encode_utf16()) {
        *slot = unit;
    }
    data
}

unsafe fn create_window() -> Result<HWND> {
    let instance = GetModuleHandleW(None)?;
    let class = w!("SeetunLiveTray");
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance.into(),
        lpszClassName: class,
        ..Default::default()
    });
    let window = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        class,
        w!("Seetun Live"),
        WS_POPUP,
        0,
        0,
        0,
        0,
        None,
        None,
        Some(instance.into()),
        None,
    )?;
    WINDOW.store(window.0 as isize, Ordering::SeqCst);
    TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::SeqCst);
    let _ = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION);
    let data = icon_data(window);
    if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
        anyhow::bail!("the tray icon could not be added");
    }
    Ok(window)
}

unsafe fn run_messages() {
    let mut message = MSG::default();
    while GetMessageW(&mut message, None, 0, 0).0 > 0 {
        let _ = TranslateMessage(&message);
        DispatchMessageW(&message);
    }
}

fn request(request: Request) {
    push(Job { request, reply: None });
}

fn open_seetun() {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(folder) = exe.parent() {
            let _ = std::process::Command::new(folder.join("seetun.exe")).spawn();
        }
    }
}

unsafe fn show_menu(window: HWND) {
    let (paused, fps) = *MENU.lock().unwrap();
    let Ok(menu) = CreatePopupMenu() else { return };
    let Ok(rates) = CreatePopupMenu() else { return };
    for choice in FPS_CHOICES {
        let label = windows::core::HSTRING::from(format!("{choice} fps"));
        let flags = if choice == fps {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        let _ = AppendMenuW(rates, flags, ID_FPS + choice as usize, &label);
    }
    let _ = AppendMenuW(menu, MF_STRING, ID_OPEN, w!("Open Seetun"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let pause_label = if paused { w!("Resume") } else { w!("Pause") };
    let _ = AppendMenuW(menu, MF_STRING, ID_PAUSE, pause_label);
    let _ = AppendMenuW(menu, MF_STRING, ID_NEXT, w!("Next wallpaper"));
    let _ = AppendMenuW(menu, MF_POPUP, rates.0 as usize, w!("Frame rate"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, ID_QUIT, w!("Quit (stops the live wallpaper)"));
    let mut at = POINT::default();
    let _ = GetCursorPos(&mut at);
    // Without this the menu would not close when the user clicks elsewhere.
    let _ = SetForegroundWindow(window);
    let _ = TrackPopupMenu(
        menu,
        TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
        at.x,
        at.y,
        Some(0),
        window,
        None,
    );
    let _ = DestroyMenu(menu);
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message != 0 && message == TASKBAR_CREATED.load(Ordering::SeqCst) {
        // Explorer restarted: the icon and the wallpaper windows are gone.
        let data = icon_data(window);
        let _ = Shell_NotifyIconW(NIM_ADD, &data);
        DISPLAY_CHANGED.store(true, Ordering::SeqCst);
        wake();
        return LRESULT(0);
    }
    match message {
        WM_TRAY => {
            match (lparam.0 & 0xFFFF) as u32 {
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(window),
                WM_LBUTTONDBLCLK => open_seetun(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            match id {
                ID_OPEN => open_seetun(),
                ID_PAUSE => {
                    let paused = MENU.lock().unwrap().0;
                    request(if paused { Request::Resume } else { Request::Pause });
                }
                ID_NEXT => request(Request::Next),
                ID_QUIT => request(Request::Quit),
                other if other > ID_FPS => request(Request::SetFps {
                    fps: (other - ID_FPS) as u32,
                }),
                _ => {}
            }
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE => {
            match wparam.0 {
                7 => LOCKED.store(true, Ordering::SeqCst),
                8 => LOCKED.store(false, Ordering::SeqCst),
                _ => {}
            }
            wake();
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            DISPLAY_CHANGED.store(true, Ordering::SeqCst);
            wake();
            LRESULT(0)
        }
        _ => DefWindowProcW(window, message, wparam, lparam),
    }
}
