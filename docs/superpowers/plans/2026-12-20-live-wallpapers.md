# Live Wallpapers Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Seetun plays video wallpapers behind the desktop icons from a resident tray process, with a Live library, a catalog, Display and Live Wallpapers tabs, using under 50 MB of RAM.

**Architecture:** New crate `seetun-live` (Win32 + Media Foundation, no UI toolkit) owns the wallpaper window, tray icon, playlists and pause rules; `seetun` (Slint UI) talks to it over a named pipe and can be closed freely. Shared types, IPC, playlist logic, providers and downloads live in `seetun-core` so they are testable without Windows. New crate `seetun-media` gives the UI video info and thumbnails.

**Tech Stack:** Rust 2021, `windows` 0.62 (Media Foundation, Direct3D11, Shell tray, pipes), Slint 1.19, ureq 3, serde/toml.

**Spec:** `docs/superpowers/specs/2026-12-20-live-wallpapers-design.md`

## Global Constraints

- Under 50 MB private working set for `seetun-live` during 30 FPS MP4 playback; GPU dedicated memory reported separately.
- Default frame rate 30, configurable to 15, 24, 30, 60.
- License GPL-3.0-or-later; reused Frame-Rust code (Apache-2.0 or MIT) keeps its notice in `THIRD_PARTY.md`.
- Providers: https only, TOML only, no code in plugins; a provider ships only if its terms allow application downloads.
- Existing static features (Discover, Library, Favorites, Windows slideshow) keep their behavior; their tests stay green.
- Docs without emojis, simple comments, English text in the repo.
- Local build and install only. Nothing is committed to `main`, tagged or published: work on branch `live-wallpapers`, git commands run in Windows PowerShell (the Linux shell cannot take git locks on the folder).
- Build target `x86_64-pc-windows-msvc` with the existing `crt-static` flag. Before finishing a task: `cargo fmt`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`.
- `CHANGELOG.md` must list the current version (a test requires it); this work is version 0.5.0.

## Review Focus

- Corrupt, zero-byte or unsupported-codec video: the previous wallpaper keeps playing, the UI shows a message, nothing crashes (Task 4, Task 6).
- Explorer restarts or a monitor is unplugged, replugged or changes resolution while playing: the wallpaper window is recreated on the right monitor (Task 4).
- A video in a playlist or slideshow is deleted or moved: it is skipped, the playlist continues (Task 2, Task 8).
- Download interrupted or disk full: no `.part` file stays and no broken item appears in the Live library (Task 5).
- Opening Seetun while `seetun-live` is starting, or two `seetun-live` launches: exactly one instance runs (Task 4).

---

### Task 1: Project skills and interface notes

**Files:**
- Create: `.claude/skills/seetun-rendering/SKILL.md`, `seetun-performance/SKILL.md`, `seetun-catalog/SKILL.md`, `seetun-ui/SKILL.md`, `seetun-integration/SKILL.md`
- Create: `THIRD_PARTY.md`

**Interfaces:** Produces: one skill per area; each states its files, the Global Constraints that touch it, and the shared interface it must not change (IPC messages, provider format, `live.toml`).

- [ ] **Step 1:** Write the five SKILL.md files (frontmatter `name`, `description`; body: owned files, rules, how to measure or test in that area). Rendering owns `crates/seetun-live`, Performance owns `scripts/measure.ps1` and memory rules, Catalog owns `sources/` and `crates/seetun-core/src/{source,library,http}.rs`, UI owns `crates/seetun/ui` and `crates/seetun/src`, Integration owns tests, installer and the final report.
- [ ] **Step 2:** Create `THIRD_PARTY.md` listing Frame-Rust (Apache-2.0 or MIT, link, what was reused) with an empty "reused" table to fill as code is taken.
- [ ] **Step 3:** Verify: each SKILL.md has valid frontmatter. Run `Get-ChildItem .claude\skills -Recurse -Filter SKILL.md | Measure-Object` Expected: Count 5.

### Task 2: Core live types, IPC, settings and playlist logic

**Files:**
- Create: `crates/seetun-core/src/live.rs`, `crates/seetun-core/tests/live.rs`
- Modify: `crates/seetun-core/src/lib.rs` (add `pub mod live;`)

**Interfaces:** Produces (all `pub`, serde-derived, in `seetun_core::live`):
- `const PIPE_NAME: &str = r"\\.\pipe\seetun-live"`
- `enum Request { Status, Apply { monitor: Option<String>, file: PathBuf }, ApplyPlaylist { monitor: Option<String>, playlist: Playlist }, Pause, Resume, Next, SetFps { fps: u32 }, Clear { monitor: Option<String> }, Quit }` (`#[serde(tag = "type", rename_all = "snake_case")]`)
- `enum Response { Ok, Status(Status), Error { message: String } }`
- `struct Status { pid: u32, paused: bool, fps: u32, monitors: Vec<MonitorStatus> }`, `struct MonitorStatus { id: String, file: Option<PathBuf>, state: PlayState }`
- `enum PlayState { Stopped, Playing, Paused(PauseReason) }`, `enum PauseReason { User, Locked, Fullscreen, Covered, Battery }`
- `struct Playlist { items: Vec<PathBuf>, shuffle: bool, interval_secs: u64 }` with `fn next_index(&self, current: Option<usize>, seed: u64, exists: &dyn Fn(&Path) -> bool) -> Option<usize>`
- `struct Conditions { user_paused: bool, locked: bool, fullscreen_app: bool, maximized_window: bool, battery_saver: bool }` and `fn decide(settings: &LiveSettings, c: &Conditions) -> Option<PauseReason>`
- `struct LiveSettings { fps: u32, pause_fullscreen: bool, pause_maximized: bool, pause_battery: bool, assignments: BTreeMap<String, Assignment> }`, `enum Assignment { File(PathBuf), Playlist(Playlist) }`, `LiveSettings::{load(&Path) -> Result<Self>, save(&self, &Path) -> Result<()>}`; defaults: fps 30, all three pause flags true.
- `fn encode(request: &Request) -> String` (one JSON line ending in `\n`), `fn decode_request(line: &str) -> Result<Request>`, same pair for `Response`.

- [ ] **Step 1: Write failing tests** in `tests/live.rs`: `request_round_trips_as_one_line` (encode then decode equals original, no inner `\n`); `settings_default_to_30_fps_and_all_pauses`; `settings_file_round_trips`; `decide_precedence_is_user_locked_fullscreen_maximized_battery` (each flag alone gives its reason; user+fullscreen gives `User`; maximized with `pause_maximized = false` gives `None`); `shuffle_never_repeats_the_current_item_when_two_or_more_exist`; `playlist_skips_missing_files` (closure `exists` false for one path); `playlist_with_no_existing_files_returns_none`; `ordered_playlist_wraps_around`; `unknown_request_type_is_an_error`.
- [ ] **Step 2:** Run `cargo test -p seetun-core --test live` Expected: FAIL (module missing).
- [ ] **Step 3:** Implement `live.rs` to the interfaces above. `next_index` uses a small xorshift on `seed` (no new dependency).
- [ ] **Step 4:** Run `cargo test -p seetun-core` Expected: all PASS.
- [ ] **Step 5:** Commit on branch `live-wallpapers`: `git add crates/seetun-core; git commit -m "core: live wallpaper messages, settings and playlist rules"`.

### Task 3: Spike - one MP4 behind the icons, measured

**Files:**
- Create: `crates/seetun-live/Cargo.toml`, `crates/seetun-live/src/main.rs`, `crates/seetun-live/src/desktop.rs`, `crates/seetun-live/src/player.rs`, `scripts/measure.ps1`
- Modify: `Cargo.toml` (workspace members add `crates/seetun-live`, `crates/seetun-media`)

**Interfaces:** Produces: `desktop::wallpaper_window(monitor_rect: RECT) -> Result<HWND>` (child of WorkerW, spawning WorkerW with message `0x052C` to Progman when missing); `player::Player::open(hwnd: HWND, file: &Path, fps: u32) -> Result<Player>` with `play(&mut self)`, `pause(&mut self)` (releases decoder and textures, keeps position), `resume(&mut self) -> Result<()>`. `scripts/measure.ps1 -Process <name> -Seconds <n>` prints `PrivateMB`, `WorkingSetMB`, `GpuDedicatedMB` (from `\GPU Process Memory(pid_*)\Dedicated Usage`) and average CPU percent, one line per second plus a summary line.

- [ ] **Step 1:** Write `measure.ps1` and verify on `explorer`: `powershell -File scripts\measure.ps1 -Process explorer -Seconds 5` Expected: five lines and a summary with numeric values.
- [ ] **Step 2:** Implement `seetun-live` as a console-less exe that opens the first monitor's wallpaper window and plays the file given as `--file <path>` with Media Foundation (media engine or source reader; choose the one that renders with GPU decode and stays smallest), presentation capped by `--fps` (default 30). No tray yet.
- [ ] **Step 3:** Run with a 3440x1440 H.264 MP4: `target\release\seetun-live.exe --file C:\test.mp4 --fps 30`; the video appears behind the icons and icons stay clickable.
- [ ] **Step 4:** Measure 60 seconds with `measure.ps1 -Process seetun-live -Seconds 60`. Record the numbers in `docs/superpowers/specs/spike-results.md` (private bytes, working set, GPU, CPU, which Media Foundation path).
- [ ] **Step 5 (gate):** If private working set is 50 MB or more, stop and bring the numbers and alternatives (smaller decode path, lower decode resolution, different player) to the user before Task 4. Otherwise commit `seetun-live spike`.

### Task 4: seetun-live as the resident process

**Files:**
- Create: `crates/seetun-live/src/{tray.rs,pipe.rs,monitors.rs,conditions.rs,instance.rs}`, `crates/seetun-live/assets/tray.ico` (copy of `crates/seetun/assets/icon.ico`)
- Modify: `crates/seetun-live/src/main.rs`, `desktop.rs`, `player.rs`

**Interfaces:** Consumes: Task 2 types, Task 3 `Player` and `wallpaper_window`. Produces: the `seetun-live.exe` command line `--headless` (start from saved `live.toml`, no UI) and the pipe server answering every `Request`.

- [ ] **Step 1:** `instance.rs`: single instance through mutex `Local\SeetunLiveSingleInstance`; a second launch asks the first to show nothing and exits. Test by launching twice: `(Get-Process seetun-live).Count` Expected: 1.
- [ ] **Step 2:** `tray.rs`: icon with menu Open Seetun (launches `seetun.exe` next to it), Pause or Resume, Next, Frame rate 15/24/30/60 (checked item), Quit. Quit destroys every wallpaper window and exits; Windows then shows the static wallpaper.
- [ ] **Step 3:** `pipe.rs`: server on `PIPE_NAME`, one thread, one JSON line per request using `live::decode_request` and `encode`. Answers `Status` with real per-monitor state; applies `Apply`, `ApplyPlaylist`, `Pause`, `Resume`, `Next`, `SetFps`, `Clear`, `Quit`; persists assignments and fps to `live.toml` after each change; restores them at start.
- [ ] **Step 4:** `monitors.rs`: one wallpaper window per monitor id (same ids as `platform::monitors`); handles `WM_DISPLAYCHANGE` and the `TaskbarCreated` message (Explorer restart) by recreating windows. `conditions.rs`: fullscreen app (`SHQueryUserNotificationState`), maximized foreground window on the monitor, battery saver, session lock; every 2 seconds feeds `live::decide`; pause releases the decoder (`Player::pause`), resume restores the position.
- [ ] **Step 5:** Corrupt file handling: `Apply` with an unreadable or unsupported file returns `Response::Error`, keeps the current wallpaper, and removes nothing. Test by sending a zero-byte `.mp4` through a small PowerShell pipe client in `scripts/pipe-test.ps1` Expected: error message returned, process still alive, old video still playing.
- [ ] **Step 6:** Verify pauses: open a fullscreen video player, then `Status` shows `Paused(Fullscreen)` and memory drops; closing it shows `Playing` within 3 seconds without the file restarting from zero. Verify Explorer restart: `Stop-Process explorer` then wallpaper window returns.
- [ ] **Step 7:** Measure again (`measure.ps1`, 60 s, playing and paused) and append to `spike-results.md`. Commit.

### Task 5: Core catalog support for videos

**Files:**
- Modify: `crates/seetun-core/src/source.rs`, `library.rs`, `http.rs`, `local.rs`, `config.rs`, `lib.rs`; `docs/PLUGINS.md`
- Create: `crates/seetun-core/tests/video.rs`, `crates/seetun-core/tests/data/video-source.json`, `plugins/example-video.toml`

**Interfaces:** Produces:
- `enum MediaKind { Image, Video }` (`Default` = `Image`, serde lowercase); `Source.kind: MediaKind` (TOML `kind = "video"`, default image); `Fields` gains `video: Option<String>`, `duration: Option<String>` (seconds), `size: Option<String>` (bytes); for `kind = "video"` the `video` pointer is required and `image` is the poster.
- `Wallpaper` gains `kind: MediaKind`, `video_url: String`, `duration_secs: u32`, `size_bytes: u64`.
- `Http::download_to(&self, url: &str, dest: &Path, max_bytes: u64) -> Result<u64>`: streams to `dest.part`, renames on success, deletes the `.part` file on any error, https only.
- `library::download_video(http: &Http, w: &Wallpaper, folder: &Path) -> Result<PathBuf>` (writes `.credit.txt` as images do); `library::video_extension_of(head: &[u8]) -> Option<&'static str>` (`mp4` when bytes 4..8 are `ftyp`, `webm` for `1A 45 DF A3`).
- `local::is_live(path: &Path) -> bool` (mp4, webm, gif), `local::live_files(folder: &Path) -> Vec<String>`; `local::LIVE_FOLDER: &str = "Live"` skipped by `local::folders`; `Config::live_dir(&self) -> Result<PathBuf>` = `download_dir()/Live`.

- [ ] **Step 1: Write failing tests** in `tests/video.rs`: `video_source_requires_the_video_pointer`; `results_carry_video_duration_and_size` (from `video-source.json`); `video_results_need_https_video_url`; `mp4_and_webm_are_recognised_by_content` and `a_png_is_not_a_video`; `live_folder_is_not_listed_as_a_library_folder`; `is_live_accepts_mp4_webm_gif_only`; `download_removes_part_file_on_failure` (local `std::net` is not https, so test `download_to` against a path whose directory is read-only/invalid and assert no `.part` remains, plus a unit test of the cleanup helper); `existing_image_sources_still_parse` (the two bundled sources, unchanged results for the Wallhaven fixture).
- [ ] **Step 2:** Run `cargo test -p seetun-core --test video` Expected: FAIL.
- [ ] **Step 3:** Implement the interfaces. The in-memory `MAX_BYTES` of `get` stays for images; `download_to` limit is passed by the caller (video limit 500 MB).
- [ ] **Step 4:** Update `docs/PLUGINS.md` with the new fields and add `plugins/example-video.toml`; the existing `the_example_plugin_is_valid` test also parses it.
- [ ] **Step 5:** Run `cargo test --workspace` Expected: PASS. Commit.

### Task 6: seetun-media (info and thumbnails)

**Files:**
- Create: `crates/seetun-media/Cargo.toml`, `src/lib.rs`, `src/windows.rs`, `src/other.rs`, `tests/media.rs`

**Interfaces:** Produces: `struct VideoInfo { width: u32, height: u32, duration_ms: u64 }`, `struct Thumb { width: u32, height: u32, rgba: Vec<u8> }`, `fn probe(path: &Path) -> Result<VideoInfo>`, `fn thumbnail(path: &Path, max_width: u32) -> Result<Thumb>` (frame near 10 percent of the duration; GIF uses the first frame through the `image` crate). Non-Windows builds return `Err` with "video info is not available on this system".

- [ ] **Step 1: Write failing tests** (Windows only, `#[cfg(windows)]`) using a 2-second generated MP4 fixture committed under `tests/data/clip.mp4` (made once with `ffmpeg -f lavfi -i testsrc=size=640x360:rate=30 -t 2 -pix_fmt yuv420p clip.mp4`): `probe_reports_size_and_duration` (640, 360, duration between 1900 and 2100 ms); `thumbnail_is_scaled_to_max_width` (width 320, rgba length is width*height*4, not all zeros); `corrupt_file_is_an_error` (zero-byte file).
- [ ] **Step 2:** Run `cargo test -p seetun-media` Expected: FAIL.
- [ ] **Step 3:** Implement with Media Foundation source reader (RGB32 output, `MF_SOURCE_READER_FIRST_VIDEO_STREAM`), starting and shutting down MF per call.
- [ ] **Step 4:** Run `cargo test -p seetun-media` Expected: PASS. Commit.

### Task 7: Providers and terms

**Files:**
- Create: `docs/PROVIDERS.md`, `crates/seetun-core/sources/<id>.toml` for each accepted provider
- Modify: `crates/seetun-core/src/source.rs` (BUNDLED list), `crates/seetun-core/tests/core.rs` (expected count)

**Interfaces:** Consumes Task 5 provider format.

- [ ] **Step 1:** For each of NASA media library, Wikimedia Commons video, Wallhaven (images, already bundled), MotionBgs, Wallsflow, Wallper: read the current terms and look for an official API or feed. Record in `docs/PROVIDERS.md`: URL checked, date, terms summary, integration method, decision (ship, user-key, rejected) and reason. Do not scrape sites that do not allow it.
- [ ] **Step 2:** For each "ship" provider write the TOML (`kind = "video"`), a fixture JSON from a real response, and a test `<id>_results_parse` asserting id, https video url, author and license are filled.
- [ ] **Step 3:** Run `cargo test -p seetun-core` Expected: PASS with the new bundled count. Run one live search per shipped provider from `scripts/provider-check.ps1` and confirm results contain a downloadable video. Commit.

### Task 8: UI client for seetun-live and the Display tab

**Files:**
- Create: `crates/seetun/src/live.rs`, `crates/seetun/ui/display.slint`
- Modify: `crates/seetun/src/main.rs`, `platform/windows.rs` (monitor names and current static wallpaper via `IDesktopWallpaper::GetWallpaper`), `ui/state.slint`, `ui/sidebar.slint`, `ui/app.slint`, `Cargo.toml` of `seetun` (add `seetun-live` as a `[[bin]]` build companion, `seetun-media`)

**Interfaces:** Produces: `live::Client::connect_or_start() -> Result<Client>` (spawns `seetun-live.exe --headless` from the same folder when the pipe is missing, waits up to 3 seconds); `Client::send(&self, Request) -> Result<Response>`; `Client::status(&self) -> Result<Status>`. Sidebar group "LIVE" with entries Live Wallpapers (view 4) and Display (view 5); Settings stays last.

- [ ] **Step 1: Write failing test** in `crates/seetun/src/live.rs` `#[cfg(test)]`: `client_reports_missing_service_clearly` (no server: `send` returns an error whose text mentions "seetun-live"), and `request_lines_use_core_encoding`.
- [ ] **Step 2:** Run `cargo test -p seetun live` Expected: FAIL. Implement `Client`. Run again Expected: PASS.
- [ ] **Step 3:** Display tab: one card per monitor from `platform::monitors()` showing name, resolution, current wallpaper (live file thumbnail or the static image), state (Playing, Paused with reason), buttons Apply static, Apply live (pick from the Live library), Pause, Resume. Status refreshes every 2 seconds only while this tab is visible.
- [ ] **Step 4:** Verify by hand on this PC: apply a live file to the monitor, pause and resume from the card, apply a static image and see playback stop for that monitor. Commit.

### Task 9: Live library (folders, import, slideshow)

**Files:**
- Create: `crates/seetun/src/livelib.rs`, `crates/seetun/ui/livelib.slint`
- Modify: `crates/seetun/src/main.rs`, `prefs.rs` (`live_order`, `live_ratings` maps, same shape as `order` and `ratings`), `ui/state.slint`, `ui/sidebar.slint`

**Interfaces:** Consumes Task 5 `local::` functions, Task 6 `thumbnail` and `probe`, Task 8 `Client`. Same screens and behavior as Library: Folders panel (Downloads plus user folders, New folder, rename, delete), Automatic and Manual order, drag to reorder, drop onto a folder to move, stars, sort; adds tiles with duration and size, import by drag and drop onto the window and by a picker, and a folder action "Use as slideshow" (interval and shuffle) that sends `ApplyPlaylist` for the chosen monitor.

- [ ] **Step 1:** Read `shelf.rs` and `gallery.rs`; reuse `gallery.rs` layout and the `local::` folder operations. Share code with `shelf.rs` only where it needs no change to its behavior; otherwise keep `livelib.rs` separate.
- [ ] **Step 2: Write failing test** (`crates/seetun/src/livelib.rs` tests): `import_copies_into_the_selected_folder_and_ignores_other_types` (temp dir with `a.mp4`, `b.txt` -> only `a.mp4` lands), `slideshow_playlist_skips_non_live_files`, `live_order_is_kept_per_folder`.
- [ ] **Step 3:** Run `cargo test -p seetun livelib` Expected: FAIL; implement; Expected: PASS.
- [ ] **Step 4:** Thumbnails are produced on a background thread into the existing thumbnail cache, never on the window thread, and only while the window is visible (see Task 11).
- [ ] **Step 5:** Verify by hand: drop an MP4 on the window, it appears in Downloads or the open folder; drag it into another folder; set a two-video folder as slideshow with a 10 second interval and watch it change; delete one file and confirm the next change skips it. Commit.

### Task 10: Live Wallpapers catalog tab

**Files:**
- Create: `crates/seetun/ui/livecatalog.slint`
- Modify: `crates/seetun/src/discover.rs` (or a new `livecatalog.rs` if `discover.rs` would grow past reasonable size), `ui/state.slint`

**Interfaces:** Consumes video providers (Task 5, 7), `library::download_video`, `Client`. Behavior: search and filters (provider, minimum resolution, duration), preview (poster, and a short looping preview from the downloaded file once present), download with progress into `Live/Downloads`, apply to a monitor, credit line (author, license, source link), resolution and file size on every tile; downloaded items show as present and are not downloaded twice.

- [ ] **Step 1: Write failing tests**: `query_uses_only_enabled_video_sources`, `tile_text_includes_resolution_size_and_author` (pure formatting function `tile_caption(&Wallpaper) -> String`), `already_downloaded_items_are_detected`.
- [ ] **Step 2:** Run, implement, run again Expected: PASS.
- [ ] **Step 3:** Verify by hand: search each shipped provider, download one item, check the credit file exists beside it, apply it, restart Seetun and see it marked as downloaded. Commit.

### Task 11: Window lifecycle and memory behavior of the UI

**Files:**
- Modify: `crates/seetun/src/main.rs`, `pictures.rs`, `discover.rs`, `livelib.rs`, `update.rs`, `platform/windows.rs`

**Interfaces:** Produces: `App::visible: AtomicBool`; helper `App::when_visible(&self, job)`; on minimize or hide the UI stops search, catalog refresh, thumbnail generation and update checks, clears the in-memory image cache and calls `platform::trim_memory()`; on restore it resumes them and re-fills the visible tiles. Closing the window exits `seetun.exe` only; `seetun-live` is not touched.

- [ ] **Step 1: Write failing test**: `jobs_are_deferred_while_hidden_and_run_after_restore` on `when_visible` with a counter.
- [ ] **Step 2:** Run, implement, run Expected: PASS.
- [ ] **Step 3:** Measure Seetun alone: visible with Live library open, then minimized for 30 seconds (`measure.ps1 -Process seetun`); record both. Confirm the wallpaper never restarts: video position keeps advancing across minimize and restore (watch `Status`).
- [ ] **Step 4:** "Start with Windows" now writes `seetun-live.exe --headless` to the Run key; opening Seetun later connects to it. Verify after a sign-out and sign-in. Commit.

### Task 12: Formats and later-phase feasibility

**Files:**
- Modify: `crates/seetun-live/src/player.rs`
- Create: `docs/LIVE-FORMATS.md`

- [ ] **Step 1:** GIF: stream frames with the `image` crate (add the `gif` feature), never keeping all frames; refuse files over 100 MB with a message. Test: `gif_plays_and_loops` by hand and `measure.ps1` for 60 s.
- [ ] **Step 2:** WebM: test a VP9 clip on this PC and record whether it plays; document the VP9 extension requirement and the exact message shown when it cannot decode.
- [ ] **Step 3:** Investigate Wallpaper Engine scene, Live2D, web and application wallpapers: for each, write in `LIVE-FORMATS.md` what is possible, memory expectation, license need (Cubism SDK terms, user-owned Wallpaper Engine files) and a verdict (supported, later, unsupported). Implement only what is clearly feasible without breaking the 50 MB goal; otherwise mark later.
- [ ] **Step 4:** Commit.

### Task 13: Regression, measurements, local install and report

**Files:**
- Create: `docs/LIVE-REPORT.md`
- Modify: `CHANGELOG.md` (0.5.0 entry), `Cargo.toml` (version), `README.md` (short Live section), `installer/seetun.iss` and `install.ps1` (include `seetun-live.exe`, no publishing)

- [ ] **Step 1:** Run `cargo fmt`, `cargo clippy --workspace --all-targets`, `cargo test --workspace` Expected: no warnings, all PASS.
- [ ] **Step 2:** Static regression by hand: Discover search and download, Library folders and ordering, Favorites, set wallpaper per monitor, Windows slideshow folder, Settings.
- [ ] **Step 3:** Measurement matrix with `measure.ps1`, 60 seconds each, for MP4 1080p, MP4 3440x1440, GIF, paused for fullscreen, idle with no wallpaper, Seetun UI visible and minimized; report private bytes, working set, GPU dedicated memory and CPU, for `seetun-live` alone, `seetun` alone and combined.
- [ ] **Step 4:** Build release (`cargo build --release --workspace`) and install on this PC by copying `seetun.exe` and `seetun-live.exe` to the existing Seetun install folder after stopping both processes; verify the shortcut still opens the new version.
- [ ] **Step 5:** Write `LIVE-REPORT.md`: what works, what does not, measured memory (with the numbers from Step 3), limitations, dependencies and licenses, provider decisions. Commit on `live-wallpapers`; do not push or tag.
