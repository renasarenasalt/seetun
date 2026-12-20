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
        PlayState::Stopped => "Static".into(),
        PlayState::Playing => "Live".into(),
        PlayState::Paused(reason) => format!(
            "Live, paused ({})",
            match reason {
                PauseReason::User => "by you",
                PauseReason::Locked => "screen locked",
                PauseReason::Fullscreen => "a full screen app is open",
                PauseReason::Covered => "a window covers it",
                PauseReason::Battery => "on battery",
            }
        ),
    }
}

/// "3440 x 1440" and the name shown on the card.
pub fn monitor_label(index: usize, monitor: &Monitor) -> (String, String) {
    (format!("Display {}", index + 1), format!("{} x {}", monitor.width, monitor.height))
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
        None => "The live player is not running. It starts when you apply a live wallpaper.".into(),
        Some(s) if s.paused => format!("Live player running (pid {}), paused by you.", s.pid),
        Some(s) => format!("Live player running (pid {}), {} FPS.", s.pid, s.fps),
    }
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
                    "Static".into(),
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
    ui.set_live_running(status.is_some());
    ui.set_live_paused(status.as_ref().is_some_and(|s| s.paused));
    if let Some(s) = &status {
        ui.set_live_fps(s.fps as i32);
    }
}

/// Asks the player (without starting it) and shows the answer.
pub(crate) fn refresh(app: &Arc<App>, window: &AppWindow) {
    render(app, window, live::status());
    // Thumbnails of what is shown, loaded once.
    let missing: Vec<String> = app
        .monitors
        .iter()
        .filter_map(platform::current_wallpaper)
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

fn monitor_id(app: &App, index: i32) -> Option<String> {
    usize::try_from(index).ok().and_then(|i| app.monitors.get(i)).map(|m| m.id.clone())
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
            Ok(_) | Err(_) => say(window, "Showing the static wallpaper"),
        }
        refresh(app, window);
    });

    on!(on_display_live, |app, window, index| {
        let Some(id) = monitor_id(app, index) else { return };
        let last = app.prefs.lock().unwrap().live_last.clone();
        if last.is_empty() || !std::path::Path::new(&last).exists() {
            say(window, "Pick a live wallpaper first");
            window.global::<Ui>().invoke_go(6);
            return;
        }
        match live::send(&Request::Apply { monitor: Some(id), file: PathBuf::from(&last) }) {
            Ok(_) => say(window, format!("Live: {}", file_name(&last))),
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
    fn cards_are_labelled_by_position_and_size() {
        let monitor = Monitor { id: "x".into(), width: 3440, height: 1440 };
        assert_eq!(monitor_label(1, &monitor), ("Display 2".into(), "3440 x 1440".into()));
    }
}
