//! What the player is doing: one wallpaper per monitor, the settings, and the
//! answer to every request.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use seetun_core::config::config_dir;
use seetun_core::live::{
    decide, Assignment, Conditions, LiveSettings, MonitorStatus, PauseReason, PlayState, Playlist, Request, Response,
    Status,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;

use crate::player::Player;
use crate::{conditions, desktop, monitors, tray};

/// Appends a line to `live.log` next to the settings.
pub fn log(message: &str) {
    if let Ok(folder) = config_dir() {
        let _ = std::fs::create_dir_all(&folder);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(folder.join("live.log"))
        {
            let seconds = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let _ = writeln!(file, "{seconds} {message}");
        }
    }
}

/// Keeps the log from growing for ever.
pub fn trim_log() {
    if let Ok(folder) = config_dir() {
        let path = folder.join("live.log");
        if std::fs::metadata(&path).map(|m| m.len() > 512 * 1024).unwrap_or(false) {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn settings_path() -> Result<PathBuf> {
    Ok(config_dir()?.join("live.toml"))
}

struct Wall {
    monitor: monitors::Monitor,
    window: Option<HWND>,
    player: Option<Player>,
    source: Option<Assignment>,
    file: Option<PathBuf>,
    index: Option<usize>,
    change_at: Option<Instant>,
    resume_at: f64,
    retry_at: Option<Instant>,
    state: PlayState,
}

impl Wall {
    fn new(monitor: monitors::Monitor) -> Wall {
        Wall {
            monitor,
            window: None,
            player: None,
            source: None,
            file: None,
            index: None,
            change_at: None,
            resume_at: 0.0,
            retry_at: None,
            state: PlayState::Stopped,
        }
    }

    fn size(&self) -> (i32, i32) {
        let r = self.monitor.rect;
        (r.right - r.left, r.bottom - r.top)
    }

    /// Plays `file` from `start_at`, replacing what plays now only when the file opens.
    fn play(&mut self, file: &Path, start_at: f64) -> Result<()> {
        let mut next = Player::load(file, start_at)?;
        // Two swap chains cannot share a window, so the old player goes first.
        self.player = None;
        let window = match self.window {
            Some(window) => window,
            None => {
                let window = desktop::wallpaper_window(self.monitor.rect)?;
                self.window = Some(window);
                window
            }
        };
        let (width, height) = self.size();
        next.attach(window, width, height)?;
        self.player = Some(next);
        self.file = Some(file.to_path_buf());
        self.state = PlayState::Playing;
        self.retry_at = None;
        Ok(())
    }

    fn stop(&mut self) {
        self.player = None;
        if let Some(window) = self.window.take() {
            unsafe {
                let _ = DestroyWindow(window);
            }
        }
        self.source = None;
        self.file = None;
        self.index = None;
        self.change_at = None;
        self.state = PlayState::Stopped;
    }

    /// Starts the first file of the assignment.
    fn start(&mut self, assignment: Assignment) -> Result<()> {
        let (file, index, change_at) = match &assignment {
            Assignment::File(file) => (file.clone(), None, None),
            Assignment::Playlist(list) => {
                let index = list
                    .next_index(None, seed(), &|p| p.is_file())
                    .context("no file of the playlist exists")?;
                (
                    list.items[index].clone(),
                    Some(index),
                    Some(Instant::now() + Duration::from_secs(list.interval_secs.max(5))),
                )
            }
        };
        self.play(&file, 0.0)?;
        self.source = Some(assignment);
        self.index = index;
        self.change_at = change_at;
        self.resume_at = 0.0;
        Ok(())
    }

    /// The next file of a playlist.
    fn advance(&mut self) -> Result<()> {
        let Some(Assignment::Playlist(list)) = self.source.clone() else {
            return Ok(());
        };
        self.change_at = Some(Instant::now() + Duration::from_secs(list.interval_secs.max(5)));
        let Some(index) = list.next_index(self.index, seed(), &|p| p.is_file()) else {
            return Ok(());
        };
        if Some(index) == self.index && self.player.is_some() {
            return Ok(());
        }
        self.play(&list.items[index].clone(), 0.0)?;
        self.index = Some(index);
        self.resume_at = 0.0;
        Ok(())
    }
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1)
        | 1
}

/// The window that shows a file before it is used.
struct Preview {
    window: HWND,
    player: Player,
}

impl Drop for Preview {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}

pub struct App {
    preview: Option<Preview>,
    settings: LiveSettings,
    path: Option<PathBuf>,
    walls: Vec<Wall>,
    user_paused: bool,
    pub quit: bool,
}

impl App {
    pub fn new() -> App {
        let path = settings_path().ok();
        let settings = match path.as_deref().map(LiveSettings::load) {
            Some(Ok(settings)) => settings,
            Some(Err(error)) => {
                log(&format!("settings not read, using defaults: {error:#}"));
                LiveSettings::default()
            }
            None => LiveSettings::default(),
        };
        let mut app = App {
            preview: None,
            settings,
            path,
            walls: Vec::new(),
            user_paused: false,
            quit: false,
        };
        app.rebuild();
        app.sync_menu();
        app
    }

    pub fn fps(&self) -> u32 {
        self.settings.fps.clamp(1, 120)
    }

    /// Something is being drawn, so frames are due.
    pub fn drawing(&self) -> bool {
        self.preview.is_some()
            || self
                .walls
                .iter()
                .any(|w| w.player.is_some() && w.state == PlayState::Playing)
    }

    /// Opens a window that plays `file` with the shape of the first monitor.
    fn preview(&mut self, file: &Path) -> Result<()> {
        self.preview = None;
        let mut player = Player::load(file, 0.0)?;
        let (width, height) = self
            .walls
            .first()
            .map(|w| w.size())
            .filter(|(w, h)| *w > 0 && *h > 0)
            .unwrap_or((16, 9));
        // As wide as the monitor's shape allows in 960 by 600 pixels.
        let scale = (960.0 / width as f64).min(600.0 / height as f64);
        let (w, h) = ((width as f64 * scale) as i32, (height as f64 * scale) as i32);
        let window = desktop::preview_window(w, h)?;
        if let Err(error) = player.attach(window, w, h) {
            unsafe {
                let _ = DestroyWindow(window);
            }
            return Err(error);
        }
        self.preview = Some(Preview { window, player });
        Ok(())
    }

    fn sync_menu(&self) {
        tray::set_menu_state(self.user_paused, self.settings.fps);
    }

    fn save(&self) {
        if let Some(path) = &self.path {
            if let Err(error) = self.settings.save(path) {
                log(&format!("settings not saved: {error:#}"));
            }
        }
    }

    /// Creates the windows again for the monitors that exist now and restores what they showed.
    pub fn rebuild(&mut self) {
        for wall in &mut self.walls {
            wall.stop();
        }
        self.walls = monitors::list().into_iter().map(Wall::new).collect();
        for wall in &mut self.walls {
            if let Some(assignment) = self.settings.assignments.get(&wall.monitor.id).cloned() {
                if let Err(error) = wall.start(assignment.clone()) {
                    log(&format!("{}: {error:#}", wall.monitor.id));
                    // Keep the assignment: the file may come back (a drive that was not ready).
                    wall.source = Some(assignment);
                    wall.retry_at = Some(Instant::now() + Duration::from_secs(10));
                }
            }
        }
        log(&format!("{} monitor(s)", self.walls.len()));
    }

    fn targets(&mut self, monitor: &Option<String>) -> Result<Vec<&mut Wall>> {
        match monitor {
            None => Ok(self.walls.iter_mut().collect()),
            Some(id) => {
                let found: Vec<&mut Wall> = self.walls.iter_mut().filter(|w| &w.monitor.id == id).collect();
                if found.is_empty() {
                    bail!("monitor {id} is not connected");
                }
                Ok(found)
            }
        }
    }

    fn assign(&mut self, monitor: &Option<String>, assignment: Assignment) -> Result<()> {
        let mut done = Vec::new();
        for wall in self.targets(monitor)? {
            wall.start(assignment.clone())
                .map_err(|e| anyhow!("{e:#}"))?;
            done.push(wall.monitor.id.clone());
        }
        for id in done {
            self.settings.assignments.insert(id, assignment.clone());
        }
        self.save();
        self.update_conditions();
        Ok(())
    }

    pub fn handle(&mut self, request: Request) -> Response {
        log(&format!("request: {request:?}"));
        let result: Result<()> = match request {
            Request::Status => return Response::Status(self.status()),
            Request::Apply { monitor, file } => self.assign(&monitor, Assignment::File(file)),
            Request::ApplyPlaylist { monitor, playlist } => self.apply_playlist(&monitor, playlist),
            Request::Pause => {
                self.user_paused = true;
                self.sync_menu();
                self.update_conditions();
                Ok(())
            }
            Request::Resume => {
                self.user_paused = false;
                self.sync_menu();
                self.update_conditions();
                Ok(())
            }
            Request::Next => {
                for wall in &mut self.walls {
                    if let Err(error) = wall.advance() {
                        log(&format!("next: {error:#}"));
                    }
                }
                Ok(())
            }
            Request::SetFps { fps } => {
                self.settings.fps = fps.clamp(1, 120);
                self.save();
                self.sync_menu();
                Ok(())
            }
            Request::Clear { monitor } => self.clear(&monitor),
            Request::Preview { file } => self.preview(&file),
            Request::ClosePreview => {
                self.preview = None;
                Ok(())
            }
            Request::Quit => {
                self.quit = true;
                Ok(())
            }
        };
        match result {
            Ok(()) => Response::Ok,
            Err(error) => {
                log(&format!("error: {error:#}"));
                Response::Error {
                    message: format!("{error:#}"),
                }
            }
        }
    }

    fn apply_playlist(&mut self, monitor: &Option<String>, playlist: Playlist) -> Result<()> {
        if !playlist.items.iter().any(|p| p.is_file()) {
            bail!("none of the files of the playlist exists");
        }
        self.assign(monitor, Assignment::Playlist(playlist))
    }

    fn clear(&mut self, monitor: &Option<String>) -> Result<()> {
        let mut cleared = Vec::new();
        for wall in self.targets(monitor)? {
            wall.stop();
            cleared.push(wall.monitor.id.clone());
        }
        for id in cleared {
            self.settings.assignments.remove(&id);
        }
        self.save();
        Ok(())
    }

    fn status(&self) -> Status {
        Status {
            pid: std::process::id(),
            paused: self.user_paused,
            fps: self.settings.fps,
            monitors: self
                .walls
                .iter()
                .map(|w| MonitorStatus {
                    id: w.monitor.id.clone(),
                    file: w.file.clone(),
                    state: w.state.clone(),
                })
                .collect(),
        }
    }

    /// Decides again whether each monitor should play. Call about every 2 seconds.
    pub fn update_conditions(&mut self) {
        let fullscreen = conditions::fullscreen_app();
        let battery = self.settings.pause_battery && conditions::battery_saver();
        let locked = tray::locked();
        for index in 0..self.walls.len() {
            if self.walls[index].source.is_none() {
                continue;
            }
            let maximized = self.settings.pause_maximized && conditions::maximized_on(self.walls[index].monitor.rect);
            let reason = decide(
                &self.settings,
                &Conditions {
                    user_paused: self.user_paused,
                    locked,
                    fullscreen_app: fullscreen,
                    maximized_window: maximized,
                    battery_saver: battery,
                },
            );
            self.apply_reason(index, reason);
        }
    }

    fn apply_reason(&mut self, index: usize, reason: Option<PauseReason>) {
        let wall = &mut self.walls[index];
        match reason {
            None => {
                if let Some(player) = &wall.player {
                    if wall.state != PlayState::Playing {
                        player.resume();
                    }
                    wall.state = PlayState::Playing;
                } else if wall.retry_at.map_or(true, |at| Instant::now() >= at) {
                    // Released while paused, or lost: open it again where it was.
                    let Some(file) = wall.file.clone().or_else(|| first_file(&wall.source)) else {
                        return;
                    };
                    if let Err(error) = wall.play(&file, wall.resume_at) {
                        log(&format!("{}: {error:#}", wall.monitor.id));
                        wall.retry_at = Some(Instant::now() + Duration::from_secs(10));
                    }
                }
            }
            Some(why @ (PauseReason::User | PauseReason::Battery)) => {
                // Nobody looks away: keep the frame on screen and stop the work.
                if let Some(player) = &wall.player {
                    player.pause();
                }
                wall.state = PlayState::Paused(why);
            }
            Some(why) => {
                // Hidden: give the decoder and the textures back.
                if let Some(player) = wall.player.take() {
                    wall.resume_at = player.position();
                }
                wall.state = PlayState::Paused(why);
            }
        }
    }

    /// Draws one frame on every monitor that plays and changes playlist files that are due.
    pub fn tick(&mut self) {
        let now = Instant::now();
        if desktop::take_preview_closed() {
            self.preview = None;
        }
        if let Some(preview) = &mut self.preview {
            if let Err(error) = preview.player.tick() {
                log(&format!("preview: {error:#}"));
                self.preview = None;
            }
        }
        for wall in &mut self.walls {
            if wall.state != PlayState::Playing {
                continue;
            }
            if wall.change_at.map_or(false, |at| now >= at) {
                if let Err(error) = wall.advance() {
                    log(&format!("playlist: {error:#}"));
                }
            }
            if let Some(player) = &mut wall.player {
                if let Err(error) = player.tick() {
                    log(&format!("frame: {error:#}"));
                    wall.resume_at = player.position();
                    wall.player = None;
                    wall.retry_at = Some(now + Duration::from_secs(3));
                }
            }
        }
    }

    pub fn shutdown(&mut self) {
        self.preview = None;
        for wall in &mut self.walls {
            wall.stop();
        }
    }
}

fn first_file(source: &Option<Assignment>) -> Option<PathBuf> {
    match source {
        Some(Assignment::File(file)) => Some(file.clone()),
        Some(Assignment::Playlist(list)) => list.items.iter().find(|p| p.is_file()).cloned(),
        None => None,
    }
}
