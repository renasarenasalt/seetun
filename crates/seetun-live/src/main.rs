//! seetun-live: draws a video behind the desktop icons and stays in the tray.
//!
//! `seetun-live.exe [--headless]` starts from `live.toml`; Seetun controls it
//! through the pipe, and the tray menu quits it.

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod conditions;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod instance;
#[cfg(windows)]
mod monitors;
#[cfg(windows)]
mod pipe;
#[cfg(windows)]
mod player;
#[cfg(windows)]
mod tray;

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    linux::run()
}

#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    macos::run()
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn main() {
    eprintln!("seetun-live only runs on Windows, Linux and macOS");
}

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    use std::time::{Duration, Instant};

    use windows::Win32::Media::timeBeginPeriod;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MsgWaitForMultipleObjects, PeekMessageW, TranslateMessage, MSG, PM_REMOVE, QS_ALLINPUT,
    };

    let Some(_single) = instance::acquire() else {
        return Ok(());
    };
    app::trim_log();
    app::log("start");
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        // Makes sleeping accurate to 1 ms, so the frame rate is steady.
        timeBeginPeriod(1);
    }
    player::startup()?;
    tray::start()?;
    pipe::start();
    let mut app = app::App::new();

    // Measuring without the trimming below: SEETUN_LIVE_NO_TRIM=1.
    let trim = std::env::var_os("SEETUN_LIVE_NO_TRIM").is_none();
    let started = Instant::now();
    let mut next_frame = started;
    let mut next_check = started;
    let mut next_trim = started + Duration::from_secs(3);
    let mut message = MSG::default();
    while !app.quit {
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        for job in tray::take_jobs() {
            let response = app.handle(job.request);
            if let Some(reply) = job.reply {
                let _ = reply.send(response);
            }
        }
        if tray::take_display_changed() {
            // Give Windows a moment to finish arranging the monitors.
            std::thread::sleep(Duration::from_millis(800));
            app.rebuild();
        }
        if app.quit {
            break;
        }
        let now = Instant::now();
        if now >= next_check {
            app.update_conditions();
            next_check = now + Duration::from_secs(2);
        }
        let period = Duration::from_micros(1_000_000 / u64::from(app.fps()));
        if app.drawing() {
            if now >= next_frame {
                app.tick();
                next_frame += period;
                if next_frame < now {
                    next_frame = now + period;
                }
            }
        } else {
            next_frame = now;
        }
        if trim && now >= next_trim {
            // Gives memory that is not in use back to Windows.
            unsafe {
                let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
            }
            next_trim = now + Duration::from_secs(3);
        }
        let mut wake_at = next_check.min(next_trim);
        if app.drawing() {
            wake_at = wake_at.min(next_frame);
        }
        let wait = wake_at.saturating_duration_since(Instant::now()).as_millis().max(1) as u32;
        unsafe {
            MsgWaitForMultipleObjects(Some(&[tray::wake_handle()]), false, wait, QS_ALLINPUT);
        }
    }
    app.shutdown();
    tray::remove_icon();
    app::log("quit");
    Ok(())
}
