//! Seetun: connects the interface (ui/) with seetun-core.
//!
//! - `discover`: searching and the gallery
//! - `shelf`: the Library and Favorites screens
//! - `panel`: header, sidebar, settings, preview and credit
//!
//! Network and file work runs on background threads. They send their results
//! back with `invoke_from_event_loop`, so the window never freezes.

// No console window in release builds on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[macro_use]
mod i18n;
mod changelog;
mod discover;
mod display;
mod gallery;
mod inbox;
mod live;
mod livecatalog;
mod panel;
mod pictures;
mod platform;
mod prefs;
mod settings;
mod shelf;
mod update;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use seetun_core::http::Http;
use seetun_core::{local, source, Config, Source};
use slint::ComponentHandle;

use crate::prefs::Prefs;

slint::include_modules!();

/// The window of this system: macOS has glass and a native menu bar.
#[cfg(target_os = "macos")]
pub(crate) type AppWindow = MacWindow;
#[cfg(not(target_os = "macos"))]
pub(crate) type AppWindow = DesktopWindow;

/// Data shared between the window and the background threads.
///
/// Never keep one of the locks while changing the window: a change can call
/// back into this program on the same thread.
pub(crate) struct App {
    pub http: Http,
    pub config: Mutex<Config>,
    pub config_path: PathBuf,
    pub prefs: Mutex<Prefs>,
    pub prefs_path: PathBuf,
    /// Every source; replaced when a plugin is installed or removed.
    pub sources: Mutex<Arc<Vec<Source>>>,
    pub monitors: Vec<platform::Monitor>,
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub discover: Mutex<discover::State>,
    pub shelf: Mutex<shelf::State>,
    pub catalog: Mutex<livecatalog::State>,
    pub panel: Mutex<panel::State>,
    /// Grows with every new search, so that late answers can be ignored.
    pub generation: AtomicU64,
}

impl App {
    /// Changes the choices made in the app and writes them down.
    /// The sources as they are now.
    pub fn sources(&self) -> Arc<Vec<Source>> {
        self.sources.lock().unwrap().clone()
    }

    pub fn remember(&self, window: &AppWindow, change: impl FnOnce(&mut Prefs)) {
        let saved = {
            let mut prefs = self.prefs.lock().unwrap();
            change(&mut prefs);
            prefs.save(&self.prefs_path)
        };
        if let Err(error) = saved {
            say(window, format!("{error:#}"));
        }
    }

    /// The library folder, ready to use.
    pub fn library(&self) -> Result<PathBuf> {
        let root = self.config.lock().unwrap().download_dir()?;
        local::prepare(&root)?;
        Ok(root)
    }
}

/// Shows a short message. FA14: each different message once; one that comes again shows its count.
pub(crate) fn say(window: &AppWindow, text: impl Into<slint::SharedString>) {
    let text = offline(&once(text.into().as_str()));
    let ui = window.global::<Ui>();
    // A message of work under way ("Downloading...") stays until the next one replaces it.
    ui.set_status_stays(text.ends_with("...") || text.ends_with('…'));
    ui.set_status(text.into());
}

/// SR19: a network error says plainly that there is no connection and that what is saved still works.
fn offline(text: &str) -> String {
    let lower = text.to_lowercase();
    let cut = [
        "dns error",
        "failed to lookup",
        "error sending request",
        "connection refused",
        "network is unreachable",
        "no such host",
        "timed out",
        "tls handshake",
    ];
    if cut.iter().any(|c| lower.contains(c)) {
        tr!("No internet connection: Seetun keeps going with what you have saved")
    } else {
        text.to_string()
    }
}

/// "a  |  a  |  b" becomes "a × 2  |  b": the same notice is not repeated on the line.
fn once(text: &str) -> String {
    let mut seen: Vec<(String, usize)> = Vec::new();
    for part in text.split("  |  ").map(str::trim).filter(|p| !p.is_empty()) {
        match seen.iter_mut().find(|(p, _)| p == part) {
            Some((_, n)) => *n += 1,
            None => seen.push((part.to_string(), 1)),
        }
    }
    seen.into_iter()
        .map(|(p, n)| if n > 1 { format!("{p} × {n}") } else { p })
        .collect::<Vec<_>>()
        .join("  |  ")
}

fn main() -> Result<()> {
    if platform::already_running() {
        return Ok(());
    }
    update::clean_up();
    let config_dir = seetun_core::config::config_dir()?;
    let plugin_dir = config_dir.join("plugins");
    std::fs::create_dir_all(&plugin_dir)?;
    let config_path = config_dir.join("settings.toml");
    let prefs_path = config_dir.join("state.toml");
    let cache_dir = directories::ProjectDirs::from("", "", "Seetun")
        .context("no home folder found")?
        .cache_dir()
        .join("thumbnails");

    let mut problems = Vec::new();
    let config = match Config::load(&config_path) {
        Ok(config) => config,
        Err(error) => {
            problems.push(format!("{error:#}"));
            Config::default()
        }
    };
    // Write the file on first run so that users have something to edit.
    if !config_path.exists() {
        config.save(&config_path)?;
    }
    if let Ok(root) = config.download_dir() {
        // One library: videos that older versions kept in a Live folder join it.
        seetun_core::local::adopt_live_folder(&root);
    }
    let (sources, plugin_problems) = source::load_all(&plugin_dir);
    problems.extend(plugin_problems);

    mac_window()?;
    let window = AppWindow::new()?;
    if cfg!(target_os = "macos") {
        // Native traffic lights over the top bar, so the bar leaves room for them.
        window.global::<Ui>().set_custom_frame(false);
        window.global::<Ui>().set_inset(72.0);
        window.global::<Ui>().set_glass(true);
        // There is no live player on macOS: hide everything about live wallpapers.
        window.global::<Ui>().set_live_supported(false);
    }
    settings::apply_theme(&window, &config.theme);

    let app = Arc::new(App {
        http: Http::default(),
        config: Mutex::new(config),
        config_path,
        prefs: Mutex::new(Prefs::load(&prefs_path)),
        prefs_path,
        sources: Mutex::new(Arc::new(sources)),
        monitors: platform::monitors(),
        config_dir,
        cache_dir,
        discover: Mutex::default(),
        shelf: Mutex::default(),
        catalog: Mutex::default(),
        panel: Mutex::default(),
        generation: AtomicU64::new(0),
    });
    if let Err(error) = app.library() {
        problems.push(format!("{error:#}"));
    }

    panel::connect(&window, &app);
    discover::connect(&window, &app);
    shelf::connect(&window, &app);
    shelf::show_pocket(&app, &window);
    // What Cardomen or Groma send arrives through the shared inbox, looked at every few seconds.
    let inbox_timer = slint::Timer::default();
    {
        let (app, weak) = (app.clone(), window.as_weak());
        inbox_timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_secs(3),
            move || {
                if let Some(window) = weak.upgrade() {
                    if visible() {
                        inbox::take(&app, &window);
                        window.global::<Ui>().set_listening(inbox::listening().into());
                    }
                }
            },
        );
    }
    display::connect(&window, &app);
    livecatalog::connect(&window, &app);
    drop_files(&window, &app);
    frame(&window);
    keep_memory_low(&window);
    if !problems.is_empty() {
        say(&window, problems.join("  |  "));
    }
    discover::start(&app, &window);
    panel::check_at_start(&app, &window);
    finish_mac_window(&window)?;
    #[cfg(target_os = "macos")]
    platform::resume_slideshow();
    window.run()?;
    Ok(())
}

/// False while the window is minimized: nothing new is searched or loaded then.
static VISIBLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub(crate) fn visible() -> bool {
    VISIBLE.load(Ordering::Relaxed)
}

/// Waits while the window is hidden, so that background work resumes on restore.
pub(crate) fn when_visible() {
    while !visible() {
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

/// Milliseconds since the program started at the last click, key or wheel turn.
static LAST_ACTIVITY: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// While the window is minimized or left alone, memory that is not in use goes
/// back to the system.
fn keep_memory_low(window: &AppWindow) {
    let weak = window.as_weak();
    let timer = slint::Timer::default();
    let mut trimmed = false;
    let mut ticks = 0u32;
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_secs(2),
        move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            use slint::winit_030::WinitWindowAccessor;
            let minimized = window.window().is_minimized()
                || window
                    .window()
                    .with_winit_window(|w| w.is_minimized())
                    .flatten()
                    .unwrap_or(false);
            VISIBLE.store(!minimized, Ordering::Relaxed);
            let idle = now_ms().saturating_sub(LAST_ACTIVITY.load(Ordering::Relaxed)) > 15_000;
            if minimized || idle {
                // Trim again every 10 s: what the program touched since then goes back too.
                ticks += 1;
                if !trimmed || ticks >= 5 {
                    platform::trim_memory();
                    trimmed = true;
                    ticks = 0;
                }
            } else {
                trimmed = false;
                ticks = 0;
            }
        },
    );
    // The timer must keep running as long as the program does.
    std::mem::forget(timer);
}

/// macOS: once the window exists, glass goes behind it and the traffic lights
/// are centered on the top bar.
#[cfg(target_os = "macos")]
fn finish_mac_window(window: &AppWindow) -> Result<()> {
    use crate::platform::macos_window;

    // The height of the top bar in the interface.
    const BAR: f64 = 56.0;
    window.show()?;
    // The native window only exists once the event loop runs, so the glass is
    // tried again until it takes. Only after a few seconds of failing does the
    // interface fall back to an opaque background.
    let weak = window.as_weak();
    let tries = std::cell::Cell::new(0u32);
    let timer = std::rc::Rc::new(slint::Timer::default());
    let handle = timer.clone();
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(150),
        move || {
            let Some(window) = weak.upgrade() else {
                handle.stop();
                return;
            };
            tries.set(tries.get() + 1);
            if macos_window::glass(window.window()) {
                macos_window::lights(window.window(), BAR);
                handle.stop();
            } else if tries.get() > 20 {
                window.global::<Ui>().set_glass(false);
                handle.stop();
            }
        },
    );
    std::mem::forget(timer);
    let weak = window.as_weak();
    window.global::<Ui>().on_lights(move || {
        if let Some(window) = weak.upgrade() {
            macos_window::lights(window.window(), BAR);
        }
    });
    macos_window::lights(window.window(), BAR);
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn finish_mac_window(_: &AppWindow) -> Result<()> {
    Ok(())
}

/// macOS: the title bar is transparent and the content runs under it, so the
/// top bar of Seetun is the title bar and the traffic lights sit on it.
#[cfg(target_os = "macos")]
fn mac_window() -> Result<()> {
    use slint::winit_030::winit::platform::macos::WindowAttributesExtMacOS;
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .with_winit_window_attributes_hook(|attributes| {
            attributes
                .with_titlebar_transparent(true)
                .with_fullsize_content_view(true)
                .with_title_hidden(true)
        })
        .select()?;
    Ok(())
}

/// Windows: a window that can show the glass behind it. If the system says no,
/// Slint picks its usual window and everything stays opaque.
#[cfg(windows)]
fn mac_window() -> Result<()> {
    let _ = slint::BackendSelector::new()
        .backend_name("winit".into())
        .with_winit_window_attributes_hook(|attributes| attributes.with_transparent(true))
        .select();
    Ok(())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn mac_window() -> Result<()> {
    Ok(())
}

/// The window has no frame: moving, resizing and the three buttons are done here.
fn frame(window: &AppWindow) {
    use slint::winit_030::{winit::window::ResizeDirection, WinitWindowAccessor};

    let ui = window.global::<Ui>();
    let weak = window.as_weak();
    ui.on_window_drag({
        let weak = weak.clone();
        move || {
            if let Some(window) = weak.upgrade() {
                window.window().with_winit_window(|w| {
                    let _ = w.drag_window();
                });
            }
        }
    });
    ui.on_window_resize({
        let weak = weak.clone();
        move |direction| {
            let direction = match direction {
                0 => ResizeDirection::North,
                1 => ResizeDirection::South,
                2 => ResizeDirection::East,
                3 => ResizeDirection::West,
                4 => ResizeDirection::NorthEast,
                5 => ResizeDirection::NorthWest,
                6 => ResizeDirection::SouthEast,
                _ => ResizeDirection::SouthWest,
            };
            if let Some(window) = weak.upgrade() {
                window.window().with_winit_window(|w| {
                    let _ = w.drag_resize_window(direction);
                });
            }
        }
    });
    ui.on_window_minimize({
        let weak = weak.clone();
        move || {
            if let Some(window) = weak.upgrade() {
                window.window().set_minimized(true);
            }
        }
    });
    ui.on_window_maximize({
        let weak = weak.clone();
        move || {
            if let Some(window) = weak.upgrade() {
                let maximized = window.window().is_maximized();
                window.window().set_maximized(!maximized);
                window.global::<Ui>().set_maximized(!maximized);
            }
        }
    });
    ui.on_window_close({
        let weak = weak.clone();
        move || {
            if let Some(window) = weak.upgrade() {
                let _ = window.hide();
            }
        }
    });
    round_corners(&weak);
}

/// A window without the system frame is a plain rectangle. Windows 11 rounds
/// the corners of a frameless window, and gives it a shadow, only when asked.
/// The window exists once the program is running, so this waits a moment.
#[cfg(windows)]
fn round_corners(weak: &slint::Weak<AppWindow>) {
    use slint::winit_030::{
        winit::platform::windows::{CornerPreference, WindowExtWindows},
        WinitWindowAccessor,
    };

    let weak = weak.clone();
    slint::Timer::single_shot(std::time::Duration::from_millis(150), move || {
        if let Some(window) = weak.upgrade() {
            let glass = window
                .window()
                .with_winit_window(|w| {
                    w.set_undecorated_shadow(true);
                    w.set_corner_preference(CornerPreference::Round);
                    // Blurred glass, Aero style, behind the coated black frame.
                    window_vibrancy::apply_acrylic(w, Some((4, 4, 5, 60))).is_ok()
                })
                .unwrap_or(false);
            window.global::<Ui>().set_glass(glass);
        }
    });
}

#[cfg(not(windows))]
fn round_corners(_: &slint::Weak<AppWindow>) {}

/// Images dragged from the file manager onto the window go into Downloads.
fn drop_files(window: &AppWindow, app: &Arc<App>) {
    use slint::winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor};

    let (app, weak) = (app.clone(), window.as_weak());
    window.window().on_winit_window_event(move |_, event| {
        let Some(window) = weak.upgrade() else {
            return EventResult::Propagate;
        };
        if matches!(
            event,
            WindowEvent::CursorMoved { .. }
                | WindowEvent::MouseInput { .. }
                | WindowEvent::MouseWheel { .. }
                | WindowEvent::KeyboardInput { .. }
        ) {
            LAST_ACTIVITY.store(now_ms(), Ordering::Relaxed);
        }
        match event {
            WindowEvent::Resized(_) => {
                let maximized = window.window().is_maximized();
                window.global::<Ui>().set_maximized(maximized);
            }
            WindowEvent::HoveredFile(_) => window.global::<Ui>().set_dropping(true),
            WindowEvent::HoveredFileCancelled => window.global::<Ui>().set_dropping(false),
            WindowEvent::DroppedFile(path) => {
                window.global::<Ui>().set_dropping(false);
                // A .toml file is a plugin; anything else is a wallpaper or a video.
                if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("toml")) {
                    panel::install_plugin(&app, &window, path);
                    return EventResult::Propagate;
                }
                shelf::import(&app, &window, path);
            }
            _ => {}
        }
        EventResult::Propagate
    });
}

#[cfg(test)]
mod notice_tests {
    #[test]
    fn a_repeated_notice_shows_once_with_its_count() {
        assert_eq!(
            super::once("Steam needs a key  |  Steam needs a key  |  Other"),
            "Steam needs a key × 2  |  Other"
        );
        assert_eq!(super::once("Saved"), "Saved");
        assert!(!super::offline("Wallhaven: error sending request for url").contains("Wallhaven"));
        assert_eq!(super::offline("Saved"), "Saved");
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;

    #[test]
    fn jobs_are_deferred_while_hidden_and_run_after_restore() {
        VISIBLE.store(false, Ordering::Relaxed);
        let begun = std::time::Instant::now();
        let waiter = std::thread::spawn(|| {
            when_visible();
            std::time::Instant::now()
        });
        std::thread::sleep(std::time::Duration::from_millis(700));
        assert!(!waiter.is_finished(), "work must wait while the window is hidden");
        VISIBLE.store(true, Ordering::Relaxed);
        let finished = waiter.join().unwrap();
        assert!(finished.duration_since(begun) >= std::time::Duration::from_millis(700));
    }
}
