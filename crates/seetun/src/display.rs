//! The Display screen: what each monitor shows and control of the live player.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use seetun_core::live::{PauseReason, PlayState, Request, Status};
use slint::{ComponentHandle, ModelRc, Timer, TimerMode, VecModel};

use crate::platform::Monitor;
use crate::{live, pictures, platform, say, App, AppWindow, DisplayCard, Ui};

/// How often the screen asks the player how it is doing, while it is shown.
const POLL: Duration = Duration::from_secs(2);

/// Words for the state of a monitor.
pub fn state_text(state: &PlayState) -> String {
    match state {
        PlayState::Stopped => tr!("Static"),
        PlayState::Playing => tr!("Live"),
        PlayState::Paused(reason) => tr!(
            "Live, paused ({})",
            tr!(match reason {
                PauseReason::User => "by you",
                PauseReason::Locked => "screen locked",
                PauseReason::Fullscreen => "a full screen app is open",
                PauseReason::Covered => "a window covers it",
                PauseReason::Battery => "on battery",
            })
        ),
    }
}

/// "3440 x 1440" and the name shown on the card.
pub fn monitor_label(index: usize, monitor: &Monitor) -> (String, String) {
    (
        format!("Display {}", index + 1),
        format!("{} x {}", monitor.width, monitor.height),
    )
}

fn file_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string()
}

fn summary(status: &Option<Status>) -> String {
    match status {
        None => tr!("The live player is not running. It starts when you apply a live wallpaper."),
        Some(s) if s.paused => tr!("Live player running (pid {}), paused by you.", s.pid),
        Some(s) => tr!("Live player running (pid {}), {} FPS.", s.pid, s.fps),
    }
}

/// Folders of My Live that hold videos, with how many.
pub fn playlist_folders(app: &App) -> Vec<(String, usize)> {
    let Ok(root) = app.config.lock().unwrap().live_dir() else {
        return Vec::new();
    };
    seetun_core::local::folders(&root)
        .into_iter()
        .map(|name| {
            let count = seetun_core::local::live_files(&root.join(&name)).len();
            (name, count)
        })
        .filter(|(_, count)| *count > 0)
        .collect()
}

/// Fills the cards from the monitors, the player and the current pictures.
pub(crate) fn render(app: &App, window: &AppWindow, status: Option<Status>) {
    let ui = window.global::<Ui>();
    let cards: Vec<DisplayCard> = app
        .monitors
        .iter()
        .enumerate()
        .map(|(i, monitor)| {
            let (name, size) = monitor_label(i, monitor);
            let playing = status
                .as_ref()
                .and_then(|s| s.monitors.iter().find(|m| m.id == monitor.id));
            let live_file = playing
                .and_then(|m| m.file.as_ref())
                .filter(|_| playing.is_some_and(|m| m.state != PlayState::Stopped));
            let (path, state) = match (live_file, playing) {
                (Some(file), Some(m)) => (file.display().to_string(), state_text(&m.state)),
                _ => (
                    platform::current_wallpaper(monitor)
                        .map(|p| p.display().to_string())
                        .unwrap_or_default(),
                    tr!("Static"),
                ),
            };
            let picture = pictures::cached(&path).map(|p| p.image).unwrap_or_default();
            DisplayCard {
                name: name.into(),
                size: size.into(),
                picture,
                wallpaper: file_name(&path).into(),
                live: live_file.is_some(),
                paused: matches!(playing.map(|m| &m.state), Some(PlayState::Paused(_))),
                state: state.into(),
            }
        })
        .collect();
    ui.set_display_cards(ModelRc::new(VecModel::from(cards)));
    ui.set_live_summary(summary(&status).into());
    ui.set_display_selected(app.prefs.lock().unwrap().display.min(app.monitors.len()) as i32);
    ui.set_live_running(status.is_some());
    ui.set_live_supported(!cfg!(target_os = "macos"));
    ui.set_live_paused(status.as_ref().is_some_and(|s| s.paused));
    {
        let prefs = app.prefs.lock().unwrap();
        ui.set_live_interval_min((prefs.live_interval / 60) as i32);
        ui.set_live_shuffle(prefs.live_shuffle);
    }
    {
        let chosen = app.prefs.lock().unwrap().live_playlist.clone();
        let lists = playlist_folders(app);
        let selected = lists.iter().any(|(n, _)| *n == chosen);
        let choices: Vec<crate::Choice> = lists
            .iter()
            .enumerate()
            .map(|(i, (name, count))| crate::Choice {
                label: format!("{name} ({count})").into(),
                note: Default::default(),
                selected: if selected { *name == chosen } else { i == 0 },
            })
            .collect();
        ui.set_display_playlists(ModelRc::new(VecModel::from(choices)));
    }
    if let Some(s) = &status {
        ui.set_live_fps(s.fps as i32);
    }
}

/// Asks the player (without starting it) and shows the answer.
pub(crate) fn refresh(app: &Arc<App>, window: &AppWindow) {
    let status = live::status();
    // Thumbnails of what is shown (a still frame for a video), loaded once.
    let playing: Vec<PathBuf> = status
        .iter()
        .flat_map(|s| &s.monitors)
        .filter(|m| m.state != PlayState::Stopped)
        .filter_map(|m| m.file.clone())
        .collect();
    render(app, window, status);
    let missing: Vec<String> = app
        .monitors
        .iter()
        .filter_map(platform::current_wallpaper)
        .chain(playing)
        .map(|p: PathBuf| p.display().to_string())
        .filter(|key| pictures::cached(key).is_none())
        .collect();
    let again = app.clone();
    pictures::load(
        app.http.clone(),
        app.cache_dir.clone(),
        window.as_weak(),
        missing,
        || true,
        move |window, _| render(&again, window, live::status()),
    );
}

/// Applies one live wallpaper to the screen chosen in the side menu, or to all.
pub(crate) fn apply_live(app: &App, window: &AppWindow, path: &std::path::Path) {
    let display = app.prefs.lock().unwrap().display;
    let monitor = display
        .checked_sub(1)
        .and_then(|i| app.monitors.get(i))
        .map(|m| m.id.clone());
    match live::send(&Request::Apply {
        monitor,
        file: path.to_path_buf(),
    }) {
        Ok(_) => {
            let text = path.display().to_string();
            app.remember(window, |prefs| prefs.live_last = text);
            say(
                window,
                tr!("Live wallpaper: {}", file_name(&path.display().to_string())),
            );
        }
        Err(error) => say(window, format!("{error:#}")),
    }
}

/// Plays a file in the preview window of the player, which is started if needed.
pub(crate) fn preview_file(window: &AppWindow, path: &std::path::Path) {
    match live::send(&Request::Preview {
        file: path.to_path_buf(),
    }) {
        Ok(_) => say(
            window,
            tr!(
                "Preview: {} (close its window when done)",
                file_name(&path.display().to_string())
            ),
        ),
        Err(error) => say(window, format!("{error:#}")),
    }
}

/// The files that a slideshow of this folder plays, in name order.
pub fn playlist_of(folder: &std::path::Path, shuffle: bool, interval_secs: u64) -> seetun_core::live::Playlist {
    seetun_core::live::Playlist {
        items: seetun_core::local::live_files(folder)
            .iter()
            .map(|n| folder.join(n))
            .collect(),
        shuffle,
        interval_secs,
    }
}

/// Plays every video of a folder, one after the other.
pub(crate) fn apply_playlist(app: &App, window: &AppWindow, folder: &std::path::Path) {
    let (display, shuffle, interval) = {
        let prefs = app.prefs.lock().unwrap();
        (prefs.display, prefs.live_shuffle, prefs.live_interval)
    };
    let playlist = playlist_of(folder, shuffle, interval);
    if playlist.items.is_empty() {
        return say(window, tr!("Add some videos to this folder first"));
    }
    let monitor = display
        .checked_sub(1)
        .and_then(|i| app.monitors.get(i))
        .map(|m| m.id.clone());
    match live::send(&Request::ApplyPlaylist { monitor, playlist }) {
        Ok(_) => say(window, tr!("Slideshow of live wallpapers started")),
        Err(error) => say(window, format!("{error:#}")),
    }
}

fn monitor_id(app: &App, index: i32) -> Option<String> {
    usize::try_from(index)
        .ok()
        .and_then(|i| app.monitors.get(i))
        .map(|m| m.id.clone())
}

pub(crate) fn connect(window: &AppWindow, app: &Arc<App>) {
    let ui = window.global::<Ui>();

    macro_rules! on {
        ($setter:ident, |$app:ident, $window:ident $(, $arg:ident)*| $body:block) => {{
            let (app, weak) = (app.clone(), window.as_weak());
            ui.$setter(move |$($arg),*| {
                let ($app, $window) = (&app, &weak.unwrap());
                $body
            });
        }};
    }

    on!(on_display_static, |app, window, index| {
        let Some(id) = monitor_id(app, index) else { return };
        // Nothing to stop when the player is not running.
        match live::peek(&Request::Clear { monitor: Some(id) }) {
            Ok(_) | Err(_) => say(window, tr!("Showing the static wallpaper")),
        }
        refresh(app, window);
    });

    on!(on_display_live, |app, window, index| {
        let Some(id) = monitor_id(app, index) else { return };
        let last = app.prefs.lock().unwrap().live_last.clone();
        if last.is_empty() || !std::path::Path::new(&last).exists() {
            say(window, tr!("Pick a live wallpaper first"));
            window.global::<Ui>().invoke_go(6);
            return;
        }
        match live::send(&Request::Apply {
            monitor: Some(id),
            file: PathBuf::from(&last),
        }) {
            Ok(_) => say(window, tr!("Live: {}", file_name(&last))),
            Err(error) => say(window, format!("{error:#}")),
        }
        refresh(app, window);
    });

    on!(on_display_pause, |app, window| {
        let _ = live::peek(&Request::Pause);
        refresh(app, window);
    });
    on!(on_display_resume, |app, window| {
        let _ = live::peek(&Request::Resume);
        refresh(app, window);
    });
    on!(on_display_fps, |app, window, fps| {
        let _ = live::peek(&Request::SetFps { fps: fps as u32 });
        refresh(app, window);
    });
    // The slideshow settings apply to the next slideshow that starts.
    on!(on_display_interval, |app, window, minutes| {
        app.remember(window, |prefs| prefs.live_interval = (minutes.max(1) as u64) * 60);
        refresh(app, window);
    });
    on!(on_display_shuffle, |app, window| {
        app.remember(window, |prefs| prefs.live_shuffle = !prefs.live_shuffle);
        refresh(app, window);
    });
    on!(on_display_pick_playlist, |app, window, index| {
        let lists = playlist_folders(app);
        if let Some((name, _)) = usize::try_from(index).ok().and_then(|i| lists.get(i)) {
            let name = name.clone();
            app.remember(window, |prefs| prefs.live_playlist = name);
        }
        refresh(app, window);
    });
    on!(on_display_playlist, |app, window, index| {
        let lists = playlist_folders(app);
        let chosen = app.prefs.lock().unwrap().live_playlist.clone();
        let Some((name, _)) = lists.iter().find(|(n, _)| *n == chosen).or_else(|| lists.first()) else {
            return say(window, tr!("Add videos to a folder of Library videos first"));
        };
        let Ok(root) = app.config.lock().unwrap().live_dir() else {
            return;
        };
        let (shuffle, interval) = {
            let prefs = app.prefs.lock().unwrap();
            (prefs.live_shuffle, prefs.live_interval)
        };
        let playlist = playlist_of(&root.join(name), shuffle, interval);
        let monitor = monitor_id(app, index);
        match live::send(&Request::ApplyPlaylist { monitor, playlist }) {
            Ok(_) => say(window, tr!("Playlist \"{}\" started", name)),
            Err(error) => say(window, format!("{error:#}")),
        }
        refresh(app, window);
    });
    on!(on_display_select, |app, window, index| {
        let count = app.monitors.len();
        app.remember(window, |prefs| prefs.display = (index.max(0) as usize).min(count));
        crate::panel::show_display(app, window);
        crate::panel::show_resolutions(app, window);
        render(app, window, live::status());
    });
    on!(on_display_next, |app, window| {
        let _ = live::peek(&Request::Next);
        refresh(app, window);
    });
    on!(on_display_start, |app, window| {
        match live::send(&Request::Status) {
            Ok(_) => say(window, tr!("Live player started")),
            Err(error) => say(window, format!("{error:#}")),
        }
        refresh(app, window);
    });
    on!(on_display_quit, |app, window| {
        let _ = live::peek(&Request::Quit);
        std::thread::sleep(Duration::from_millis(300));
        refresh(app, window);
    });

    // While the screen is shown, keep it up to date.
    let (app, weak) = (app.clone(), window.as_weak());
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, POLL, move || {
        if let Some(window) = weak.upgrade() {
            if window.global::<Ui>().get_view() == 5 {
                render(&app, &window, live::status());
            }
        }
    });
    // The timer lives as long as the program.
    std::mem::forget(timer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_text_names_the_reason() {
        assert_eq!(state_text(&PlayState::Playing), "Live");
        assert_eq!(state_text(&PlayState::Stopped), "Static");
        assert!(state_text(&PlayState::Paused(PauseReason::Fullscreen)).contains("full screen"));
    }

    #[test]
    fn slideshow_playlist_skips_non_live_files() {
        let folder = std::env::temp_dir().join(format!("seetun-playlist-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["b.mp4", "a.webm", "c.gif", "d.jpg", "e.txt"] {
            std::fs::write(folder.join(name), b"x").unwrap();
        }
        let list = playlist_of(&folder, true, 90);
        let names: Vec<_> = list
            .items
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap().to_string())
            .collect();
        assert_eq!(names, ["a.webm", "b.mp4", "c.gif"]);
        assert!(list.shuffle);
        assert_eq!(list.interval_secs, 90);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn cards_are_labelled_by_position_and_size() {
        let monitor = Monitor {
            id: "x".into(),
            width: 3440,
            height: 1440,
        };
        assert_eq!(monitor_label(1, &monitor), ("Display 2".into(), "3440 x 1440".into()));
    }
}
