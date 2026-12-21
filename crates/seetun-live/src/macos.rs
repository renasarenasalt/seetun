//! The live wallpaper player on macOS (experimental, written without a Mac at hand).
//!
//! One borderless window per screen sits at the level of the desktop, behind the
//! icons and every other window, and shows the video with `AVPlayerLayer`. A
//! looper repeats it without a gap. The program listens on a Unix socket with
//! the same messages as the Windows and Linux players; the socket is served by
//! a thread and everything that touches the windows runs on the main thread.
//! It has no menu bar icon, ignores the frame rate setting and does not pause
//! for full screen apps yet.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSEventMask, NSScreen, NSWindow,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_av_foundation::{
    AVLayerVideoGravityResizeAspectFill, AVPlayer, AVPlayerItem, AVPlayerLayer, AVPlayerLooper, AVQueuePlayer,
};
use objc2_foundation::{NSArray, NSDate, NSDefaultRunLoopMode, NSString, NSURL};
use objc2_quartz_core::CALayer;
use seetun_core::live::{self, Assignment, MonitorStatus, PauseReason, PlayState, Playlist, Request, Response, Status};

/// The key of a slot that covers every screen.
const ALL: &str = "*";

/// The level of the desktop picture (`kCGDesktopWindowLevel`): under the icons.
const DESKTOP_LEVEL: isize = -2_147_483_623;

type Job = (Request, Sender<Response>);

/// A video playing in one window per screen.
struct Playback {
    player: Retained<AVQueuePlayer>,
    // Kept alive: the looper stops when it is dropped.
    _looper: Retained<AVPlayerLooper>,
    windows: Vec<Retained<NSWindow>>,
}

impl Playback {
    fn new(mtm: MainThreadMarker, screens: &[usize], file: &Path, paused: bool) -> Result<Playback> {
        let all = NSScreen::screens(mtm);
        let path = NSString::from_str(&file.display().to_string());
        let url = NSURL::fileURLWithPath(&path);
        let item = unsafe { AVPlayerItem::playerItemWithURL(&url, mtm) };
        let player = unsafe { AVQueuePlayer::queuePlayerWithItems(&NSArray::new(), mtm) };
        let looper = unsafe { AVPlayerLooper::playerLooperWithPlayer_templateItem(&player, &item) };
        unsafe { player.setMuted(true) };
        let mut windows = Vec::new();
        for &index in screens {
            let Some(screen) = all.get(index) else { continue };
            let frame = screen.frame();
            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    mtm.alloc::<NSWindow>(),
                    frame,
                    NSWindowStyleMask::Borderless,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            unsafe { window.setReleasedWhenClosed(false) };
            window.setLevel(DESKTOP_LEVEL);
            window.setOpaque(true);
            window.setBackgroundColor(Some(&NSColor::blackColor()));
            window.setIgnoresMouseEvents(true);
            window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::IgnoresCycle
                    | NSWindowCollectionBehavior::FullScreenAuxiliary,
            );
            window.setFrame_display(frame, true);
            if let Some(view) = window.contentView() {
                let base_player: &AVPlayer = &player;
                let layer = unsafe { AVPlayerLayer::playerLayerWithPlayer(Some(base_player)) };
                layer.setFrame(view.bounds());
                unsafe {
                    if let Some(gravity) = AVLayerVideoGravityResizeAspectFill {
                        layer.setVideoGravity(gravity);
                    }
                }
                let base_layer: &CALayer = &layer;
                view.setLayer(Some(base_layer));
                view.setWantsLayer(true);
            }
            window.orderBack(None);
            windows.push(window);
        }
        if windows.is_empty() {
            bail!("there is no screen to draw on");
        }
        if !paused {
            unsafe { player.play() };
        }
        Ok(Playback {
            player,
            _looper: looper,
            windows,
        })
    }

    fn set_paused(&self, paused: bool) {
        unsafe {
            if paused {
                self.player.pause();
            } else {
                self.player.play();
            }
        }
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        unsafe { self.player.pause() };
        for window in &self.windows {
            window.orderOut(None);
            window.close();
        }
    }
}

struct Slot {
    assignment: Assignment,
    playback: Playback,
    current: PathBuf,
    index: Option<usize>,
    since: Instant,
}

struct Player {
    mtm: MainThreadMarker,
    slots: BTreeMap<String, Slot>,
    paused: bool,
    fps: u32,
    quit: bool,
    /// The size and place of each screen the windows were made for.
    layout: Vec<(i64, i64, i64, i64)>,
}

pub fn run() -> Result<()> {
    let path = live::socket_path();
    if UnixStream::connect(&path).is_ok() {
        // Another player is already running.
        return Ok(());
    }
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).with_context(|| format!("cannot listen on {}", path.display()))?;
    let mtm = MainThreadMarker::new().context("the player must start on the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    // No Dock icon and no menu bar.
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();

    let (jobs, inbox) = channel::<Job>();
    std::thread::spawn(move || accept_loop(listener, jobs));

    let mut player = Player {
        mtm,
        slots: BTreeMap::new(),
        paused: false,
        fps: 30,
        quit: false,
        layout: screen_layout(mtm),
    };
    let mut next_screen_check = Instant::now() + Duration::from_secs(2);
    while !player.quit {
        player.serve(&inbox);
        player.tick();
        if Instant::now() >= next_screen_check {
            player.follow_screens();
            next_screen_check = Instant::now() + Duration::from_secs(2);
        }
        // Lets the windows and the video layers do their work for a moment.
        let until = NSDate::dateWithTimeIntervalSinceNow(0.05);
        loop {
            let mode = unsafe { NSDefaultRunLoopMode };
            let event = app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&until), mode, true);
            match event {
                Some(event) => app.sendEvent(&event),
                None => break,
            }
        }
    }
    player.slots.clear();
    let _ = std::fs::remove_file(&path);
    Ok(())
}

/// Takes connections and passes their requests to the main thread.
fn accept_loop(listener: UnixListener, jobs: Sender<Job>) {
    for stream in listener.incoming().flatten() {
        let _ = serve_stream(&jobs, stream);
    }
}

fn serve_stream(jobs: &Sender<Job>, stream: UnixStream) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line)?;
    let response = match live::decode_request(&line) {
        Ok(request) => {
            let (reply, answer) = channel();
            jobs.send((request, reply)).context("the player is closing")?;
            answer
                .recv_timeout(Duration::from_secs(5))
                .unwrap_or_else(|_| Response::Error {
                    message: "the player did not answer in time".into(),
                })
        }
        Err(error) => Response::Error {
            message: format!("{error:#}"),
        },
    };
    let mut writer = &stream;
    writer.write_all(live::encode(&response).as_bytes())?;
    writer.flush()?;
    Ok(())
}

fn screen_layout(mtm: MainThreadMarker) -> Vec<(i64, i64, i64, i64)> {
    NSScreen::screens(mtm)
        .iter()
        .map(|s| {
            let f = s.frame();
            (
                f.origin.x as i64,
                f.origin.y as i64,
                f.size.width as i64,
                f.size.height as i64,
            )
        })
        .collect()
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
    fn serve(&mut self, inbox: &Receiver<Job>) {
        while let Ok((request, reply)) = inbox.try_recv() {
            let response = self.handle(request).unwrap_or_else(|error| Response::Error {
                message: format!("{error:#}"),
            });
            let _ = reply.send(response);
        }
    }

    /// The screens a slot key draws on.
    fn screens_of(&self, key: &str) -> Result<Vec<usize>> {
        let count = self.layout.len();
        if key == ALL {
            return Ok((0..count).collect());
        }
        match key.parse::<usize>() {
            Ok(index) if index < count => Ok(vec![index]),
            _ => bail!("there is no screen {key}"),
        }
    }

    fn assign(&mut self, monitor: Option<String>, assignment: Assignment) -> Result<()> {
        let key = monitor.unwrap_or_else(|| ALL.to_string());
        let Some((file, index)) = pick(&assignment, None) else {
            bail!("none of the videos exist");
        };
        if !file.exists() {
            bail!("{} does not exist", file.display());
        }
        let screens = self.screens_of(&key)?;
        // The new video goes on top before the old one is taken away, so there is no flash.
        let playback = Playback::new(self.mtm, &screens, &file, self.paused)?;
        if key == ALL {
            self.slots.clear();
        } else {
            self.slots.remove(&key);
            self.slots.remove(ALL);
        }
        self.slots.insert(
            key,
            Slot {
                assignment,
                playback,
                current: file,
                index,
                since: Instant::now(),
            },
        );
        Ok(())
    }

    fn clear(&mut self, monitor: Option<&str>) {
        match monitor {
            Some(key) => {
                self.slots.remove(key);
            }
            None => self.slots.clear(),
        }
    }

    /// Shows the next item of a playlist on one slot.
    fn advance(&mut self, key: &str) {
        let Ok(screens) = self.screens_of(key) else { return };
        let (mtm, paused) = (self.mtm, self.paused);
        let Some(slot) = self.slots.get_mut(key) else { return };
        if let Some((file, index)) = pick(&slot.assignment, slot.index) {
            if let Ok(playback) = Playback::new(mtm, &screens, &file, paused) {
                slot.playback = playback;
                slot.current = file;
                slot.index = index;
            }
        }
        slot.since = Instant::now();
    }

    /// Runs often: rotates playlists.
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

    /// Draws again on the screens after one is plugged in, removed or moved.
    fn follow_screens(&mut self) {
        let layout = screen_layout(self.mtm);
        if layout == self.layout {
            return;
        }
        self.layout = layout;
        let keys: Vec<String> = self.slots.keys().cloned().collect();
        for key in keys {
            let Ok(screens) = self.screens_of(&key) else {
                self.slots.remove(&key);
                continue;
            };
            let (mtm, paused) = (self.mtm, self.paused);
            if let Some(slot) = self.slots.get_mut(&key) {
                match Playback::new(mtm, &screens, &slot.current, paused) {
                    Ok(playback) => slot.playback = playback,
                    Err(_) => {
                        self.slots.remove(&key);
                    }
                }
            }
        }
    }

    fn state_of(&self, key: &str) -> (Option<PathBuf>, PlayState) {
        match self.slots.get(key) {
            Some(slot) if self.paused => (Some(slot.current.clone()), PlayState::Paused(PauseReason::User)),
            Some(slot) => (Some(slot.current.clone()), PlayState::Playing),
            None => (None, PlayState::Stopped),
        }
    }

    fn status(&self) -> Status {
        let monitors = (0..self.layout.len())
            .map(|i| {
                let id = i.to_string();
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
            slot.playback.set_paused(paused);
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
            // The system decides the frame rate of the video.
            Request::SetFps { fps } => self.fps = fps.clamp(1, 120),
            Request::Clear { monitor } => self.clear(monitor.as_deref()),
            Request::Preview { file } => {
                // The video opens in the player the system uses for that kind of file.
                std::process::Command::new("open")
                    .arg(file)
                    .spawn()
                    .context("the preview could not be opened")?;
            }
            Request::ClosePreview => {}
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
}
