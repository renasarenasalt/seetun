//! The live wallpaper player on Linux (experimental).
//!
//! Linux has no single way to draw behind the desktop, so this program drives
//! a video player that can: `mpvpaper` on Wayland compositors that have layer
//! shell (Hyprland, Sway and others), or `mpv` drawing into the root window on
//! X11. It listens on a Unix socket with the same messages as the Windows
//! player. It has no tray icon and does not pause for full screen apps yet.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use seetun_core::live::{self, Assignment, MonitorStatus, PauseReason, PlayState, Playlist, Request, Response, Status};

/// The key of a slot that covers every monitor.
const ALL: &str = "*";

/// What draws the video.
#[derive(Debug, Clone, PartialEq)]
enum Backend {
    /// `mpvpaper`, which knows the outputs by name.
    Mpvpaper,
    /// `mpv` inside the root window of X11 (the id of that window).
    Root(String),
}

struct Slot {
    assignment: Assignment,
    child: Option<Child>,
    current: Option<PathBuf>,
    index: Option<usize>,
    since: Instant,
}

struct Player {
    slots: BTreeMap<String, Slot>,
    preview: Option<Child>,
    paused: bool,
    fps: u32,
    quit: bool,
}

pub fn run() -> Result<()> {
    let path = live::socket_path();
    if UnixStream::connect(&path).is_ok() {
        // Another player is already running.
        return Ok(());
    }
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).with_context(|| format!("cannot listen on {}", path.display()))?;
    listener.set_nonblocking(true)?;
    let mut player = Player {
        slots: BTreeMap::new(),
        preview: None,
        paused: false,
        fps: 30,
        quit: false,
    };
    while !player.quit {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = serve(&mut player, stream);
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(error) => return Err(error.into()),
        }
        player.tick();
        std::thread::sleep(Duration::from_millis(100));
    }
    player.stop_all();
    let _ = std::fs::remove_file(&path);
    Ok(())
}

fn serve(player: &mut Player, stream: UnixStream) -> Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line)?;
    let response = match live::decode_request(&line) {
        Ok(request) => player.handle(request).unwrap_or_else(|error| Response::Error {
            message: format!("{error:#}"),
        }),
        Err(error) => Response::Error {
            message: format!("{error:#}"),
        },
    };
    let mut writer = &stream;
    writer.write_all(live::encode(&response).as_bytes())?;
    writer.flush()?;
    Ok(())
}

fn which(program: &str) -> Option<PathBuf> {
    std::env::var_os("PATH")?
        .to_str()?
        .split(':')
        .map(|dir| Path::new(dir).join(program))
        .find(|candidate| candidate.is_file())
}

/// Finds a way to draw behind the desktop on this computer.
fn detect() -> Result<Backend> {
    if which("mpvpaper").is_some() {
        return Ok(Backend::Mpvpaper);
    }
    let wayland = std::env::var("XDG_SESSION_TYPE")
        .map(|t| t == "wayland")
        .unwrap_or(false);
    if !wayland && std::env::var_os("DISPLAY").is_some() && which("mpv").is_some() {
        let output = Command::new("xwininfo")
            .arg("-root")
            .output()
            .context("install xwininfo (x11-utils) to draw on the X11 desktop")?;
        let text = String::from_utf8_lossy(&output.stdout);
        let id = text
            .lines()
            .find(|line| line.contains("Window id:"))
            .and_then(|line| line.split_whitespace().find(|word| word.starts_with("0x")))
            .context("could not read the root window of X11")?;
        return Ok(Backend::Root(id.to_string()));
    }
    bail!("Live wallpapers on Linux need mpvpaper (Wayland) or mpv with X11. Install one of them and try again")
}

/// Names of the connected screens, from xrandr.
fn outputs() -> Vec<String> {
    let Ok(output) = Command::new("xrandr").arg("--query").output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| line.contains(" connected"))
        .filter_map(|line| line.split_whitespace().next().map(str::to_string))
        .collect()
}

fn spawn(backend: &Backend, monitor: &str, file: &Path) -> Result<Child> {
    let mut command = match backend {
        Backend::Mpvpaper => {
            let mut command = Command::new("mpvpaper");
            command
                .args(["-o", "no-audio loop hwdec=auto"])
                .arg(if monitor == ALL { "ALL" } else { monitor });
            command
        }
        Backend::Root(id) => {
            let mut command = Command::new("mpv");
            command.args([
                "--no-audio",
                "--loop-file=inf",
                "--no-input-default-bindings",
                "--really-quiet",
                "--hwdec=auto",
            ]);
            command.arg(format!("--wid={id}"));
            command
        }
    };
    command
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command.spawn().context("the video player could not be started")
}

fn signal(child: &Child, name: &str) {
    let _ = Command::new("kill")
        .arg(format!("-{name}"))
        .arg(child.id().to_string())
        .status();
}

fn stop(child: &mut Option<Child>) {
    if let Some(mut running) = child.take() {
        // A stopped process only dies after it is continued.
        signal(&running, "CONT");
        let _ = running.kill();
        let _ = running.wait();
    }
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

/// The file an assignment shows next, and its index in a playlist.
fn pick(assignment: &Assignment, current: Option<usize>) -> Option<(PathBuf, Option<usize>)> {
    match assignment {
        Assignment::File(path) => Some((path.clone(), None)),
        Assignment::Playlist(list) => {
            let index = list.next_index(current, seed(), &|p| p.exists())?;
            Some((list.items[index].clone(), Some(index)))
        }
    }
}

impl Player {
    fn assign(&mut self, monitor: Option<String>, assignment: Assignment) -> Result<()> {
        let backend = detect()?;
        let key = monitor.unwrap_or_else(|| ALL.to_string());
        let Some((file, index)) = pick(&assignment, None) else {
            bail!("none of the videos exist");
        };
        if !file.exists() {
            bail!("{} does not exist", file.display());
        }
        if key == ALL {
            self.clear(None);
        } else {
            self.clear(Some(&key));
            if let Some(mut all) = self.slots.remove(ALL) {
                stop(&mut all.child);
            }
        }
        let mut child = spawn(&backend, &key, &file)?;
        if self.paused {
            signal(&child, "STOP");
        }
        let _ = &mut child;
        self.slots.insert(
            key,
            Slot {
                assignment,
                child: Some(child),
                current: Some(file),
                index,
                since: Instant::now(),
            },
        );
        Ok(())
    }

    fn clear(&mut self, monitor: Option<&str>) {
        match monitor {
            Some(key) => {
                if let Some(mut slot) = self.slots.remove(key) {
                    stop(&mut slot.child);
                }
            }
            None => {
                for slot in self.slots.values_mut() {
                    stop(&mut slot.child);
                }
                self.slots.clear();
            }
        }
    }

    fn stop_all(&mut self) {
        self.clear(None);
        stop(&mut self.preview);
    }

    /// Shows the next item of a playlist on one slot.
    fn advance(&mut self, key: &str) {
        let Ok(backend) = detect() else { return };
        let paused = self.paused;
        let Some(slot) = self.slots.get_mut(key) else { return };
        if let Some((file, index)) = pick(&slot.assignment, slot.index) {
            stop(&mut slot.child);
            if let Ok(child) = spawn(&backend, key, &file) {
                if paused {
                    signal(&child, "STOP");
                }
                slot.child = Some(child);
                slot.current = Some(file);
                slot.index = index;
            }
        }
        slot.since = Instant::now();
    }

    /// Runs every 100 ms: rotates playlists.
    fn tick(&mut self) {
        if self.paused {
            return;
        }
        let due: Vec<String> = self
            .slots
            .iter()
            .filter(|(_, slot)| match &slot.assignment {
                Assignment::Playlist(Playlist { interval_secs, .. }) => {
                    slot.since.elapsed() >= Duration::from_secs((*interval_secs).max(5))
                }
                Assignment::File(_) => false,
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in due {
            self.advance(&key);
        }
    }

    fn state_of(&mut self, key: &str) -> (Option<PathBuf>, PlayState) {
        let paused = self.paused;
        let slot = self.slots.get_mut(key).or(None);
        match slot {
            Some(slot) => {
                let alive = slot
                    .child
                    .as_mut()
                    .map(|c| matches!(c.try_wait(), Ok(None)))
                    .unwrap_or(false);
                let state = if !alive {
                    PlayState::Stopped
                } else if paused {
                    PlayState::Paused(PauseReason::User)
                } else {
                    PlayState::Playing
                };
                (slot.current.clone(), state)
            }
            None => (None, PlayState::Stopped),
        }
    }

    fn status(&mut self) -> Status {
        let mut ids = outputs();
        for key in self.slots.keys() {
            if key != ALL && !ids.contains(key) {
                ids.push(key.clone());
            }
        }
        let monitors = ids
            .into_iter()
            .map(|id| {
                let key = if self.slots.contains_key(&id) {
                    id.clone()
                } else {
                    ALL.to_string()
                };
                let (file, state) = self.state_of(&key);
                MonitorStatus { id, file, state }
            })
            .collect();
        Status {
            pid: std::process::id(),
            paused: self.paused,
            fps: self.fps,
            monitors,
        }
    }

    fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        for slot in self.slots.values() {
            if let Some(child) = &slot.child {
                signal(child, if paused { "STOP" } else { "CONT" });
            }
        }
    }

    fn handle(&mut self, request: Request) -> Result<Response> {
        match request {
            Request::Status => return Ok(Response::Status(self.status())),
            Request::Apply { monitor, file } => self.assign(monitor, Assignment::File(file))?,
            Request::ApplyPlaylist { monitor, playlist } => self.assign(monitor, Assignment::Playlist(playlist))?,
            Request::Pause => self.set_paused(true),
            Request::Resume => self.set_paused(false),
            Request::Next => {
                let keys: Vec<String> = self.slots.keys().cloned().collect();
                for key in keys {
                    self.advance(&key);
                }
            }
            Request::SetFps { fps } => self.fps = fps.clamp(1, 120),
            Request::Clear { monitor } => self.clear(monitor.as_deref()),
            Request::Preview { file } => {
                stop(&mut self.preview);
                if which("mpv").is_none() {
                    bail!("install mpv to preview live wallpapers");
                }
                let child = Command::new("mpv")
                    .args([
                        "--no-audio",
                        "--loop-file=inf",
                        "--ontop",
                        "--autofit=60%",
                        "--really-quiet",
                    ])
                    .arg(file)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .context("mpv could not be started")?;
                self.preview = Some(child);
            }
            Request::ClosePreview => stop(&mut self.preview),
            Request::Quit => self.quit = true,
        }
        Ok(Response::Ok)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_picked_as_itself() {
        let (file, index) = pick(&Assignment::File("a.mp4".into()), None).unwrap();
        assert_eq!(file, PathBuf::from("a.mp4"));
        assert_eq!(index, None);
    }

    #[test]
    fn a_playlist_without_existing_files_picks_nothing() {
        let list = Playlist {
            items: vec!["/definitely/not/here.mp4".into()],
            ..Default::default()
        };
        assert!(pick(&Assignment::Playlist(list), None).is_none());
    }

    #[test]
    fn status_of_an_idle_player_is_stopped() {
        let mut player = Player {
            slots: BTreeMap::new(),
            preview: None,
            paused: false,
            fps: 30,
            quit: false,
        };
        assert!(player.status().monitors.iter().all(|m| m.state == PlayState::Stopped));
    }
}
