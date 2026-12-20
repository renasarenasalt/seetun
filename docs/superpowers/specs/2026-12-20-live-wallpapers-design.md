# Live wallpapers for Seetun - design

Status: approved by the user on 2026-12-20 (with the Live library section below added the same day). Local build only, nothing is published until the user decides.

## Intent

The user wants animated wallpapers at hand: browse, download and apply them from
inside Seetun, keep them running with very little memory, and keep the existing
static wallpaper features. Online (web) live wallpapers are enough as a source;
local files can also be imported.

## Goals

- Reliable native video wallpaper (MP4 first) behind the desktop icons, per monitor.
- Under 50 MB of RAM (private working set of the player process) during 30 FPS video playback, lower where possible.
- Live Wallpapers tab (browse, search, preview, download, apply, import, playlists, credits) and Display tab (per monitor, static or live, pause, resume).
- Provider plugins for online catalogs, added without changing Seetun's code.
- Seetun's window can be closed or minimized while the wallpaper keeps playing.

## Non-goals

- No promise of Wallpaper Engine compatibility. Scenes (2D/3D), Live2D, web and application wallpapers are a later phase and may end up unsupported.
- No publishing, installer changes for release, or auto-update changes in this work.
- No scraping of sites whose terms do not allow applications to download from them.

## Anti-goals (failure even if it "works")

- Seetun's UI memory counted inside the wallpaper's memory budget.
- The wallpaper restarting when the Seetun window is opened, closed or restored.
- Static wallpaper features (Discover, Library, Favorites, slideshow folder) changing behavior.

## Architecture (chosen: separate resident process)

```
seetun.exe        UI (Slint). Starts on demand. Talks to seetun-live over a named pipe.
seetun-live.exe   Resident, headless, tray icon. Draws the wallpaper. Owns playlists and rules.
seetun-core       Shared: provider format, downloads, live library, IPC messages, settings.
```

- `seetun-live` has no UI toolkit, only Win32 and Media Foundation through the `windows` crate that Seetun already uses. Tray icon menu: Open Seetun, Pause / Resume, Next, Frame rate (15, 24, 30, 60), Quit.
- Quit from the tray stops the wallpaper: the window it created is destroyed and Windows shows the normal static wallpaper again.
- Closing the Seetun window never stops `seetun-live`. Opening Seetun when it is not running starts it; opening it from the tray starts `seetun.exe` (the existing single instance check brings the window forward).
- "Start with Windows" starts `seetun-live --headless`, not the UI.
- Wallpaper window: a child of the desktop's WorkerW window (the standard technique), one per monitor, so icons stay on top.
- IPC: named pipe `\\.\pipe\seetun-live`, one JSON message per line (`status`, `apply`, `pause`, `resume`, `next`, `set_fps`, `set_playlist`, `quit`). The message types live in `seetun-core` and are tested there. The state the player needs on restart is in `live.toml` (settings folder), so the UI is optional.

## Playback and memory rules

- Video: Windows Media Foundation (hardware decode, nothing to bundle). Presentation is capped at the configured rate (default 30 FPS) regardless of the source rate.
- Fullscreen app, locked screen, battery saver or covered desktop: playback pauses and the decoder and textures are released; resume restarts at the saved position without reloading the file.
- Seetun window minimized or hidden: the UI process drops its image cache, stops search, catalog refresh and thumbnail work, and trims memory. Restored: those resume. The wallpaper is not touched either way.
- Measurements always report private working set and GPU dedicated memory separately, for `seetun-live` alone, `seetun` alone and both together. The 18-45 MB and 2.3-6 MB figures quoted for Frame-Rust are not used as targets until the same split is known.

## Formats

| Format | Plan |
| --- | --- |
| MP4 (H.264) | Supported, main target |
| WebM | Depends on the Windows VP9 extension; tested on this PC, documented as a limit |
| GIF | Streamed frame by frame; very large GIFs are refused with a message |
| Wallpaper Engine scene | Phase 3, only if feasible; needs the user's own Wallpaper Engine files; may stay unsupported |
| Live2D | Phase 3, same condition (Cubism SDK license must be checked) |
| Web, application | Not planned: a browser engine cannot meet the memory goal. Documented as unsupported. |
| Playlists | Supported: ordered or shuffled, interval, stored in `live.toml` |

## Live library (added at approval)

The user's own videos are first class. A separate "Live" section sits beside Library,
built the same way, so nothing about static wallpapers changes:

- Own root folder (`<pictures>/Seetun/Live`), with a "Downloads" folder for catalog downloads and any folders the user creates.
- Import by drag and drop onto the window, a file picker, or by copying files into a folder. MP4 first; other formats are accepted only if the format table says supported.
- Same tools as Library: folders (create, rename, move items by dragging), Automatic and Manual order, drag to reorder, favorites and stars, sort, remove.
- Tiles show a still frame and, on hover, a short preview; each shows resolution, duration and file size, plus the credit when it came from a catalog.
- Slideshow: a folder of live wallpapers (or Library images, mixed) can be set as a playlist from the folder's top bar, with interval and shuffle, per monitor. This replaces nothing: the existing Windows slideshow for image folders stays.
- Thumbnails are generated by the UI process and cached; `seetun-live` never generates them.

## Catalog and providers

- The existing TOML provider format gets `kind = "video"` with fields for video address, preview, duration, file size, author, license and page. Same rules as today: https only, no code, a broken plugin is ignored with a message.
- Downloads go to a `live` folder inside the library with a credit file next to each video (author, source link, license). Existing static downloads are unchanged.
- Candidate providers are checked one by one for terms and an API or feed: Wikimedia Commons (already bundled for images), NASA media library, Wallhaven (images only, kept for static), MotionBgs, Wallsflow, Wallper. A provider ships only if its terms allow an application to search and download; the rest are listed as rejected with the reason in the final report.

## Interface

- New sidebar group "Live": Live Wallpapers and Display, below Discover, Library and Favorites. The current look is kept; screens that need it are reworked, not restyled.
- Display: one card per monitor with the current wallpaper, static or live, apply, pause, resume.
- Live Wallpapers: grid with preview on hover, search and filters, download, apply, import file, playlists with shuffle, creator credit, resolution and size on each item.

## Work split (after the shared interface is frozen)

Rendering, Performance, Catalog, UI, Integration and testing. Each gets a project skill in `.claude/skills/` and one agent. The interface freeze is `seetun-core` IPC messages, the provider format and the `live.toml` schema, written and tested first.

## Plan shape and risks

1. Spike: play one MP4 behind the icons from a bare `seetun-live.exe` and measure memory. If it cannot reach 50 MB the approach is revisited before anything else is built.
2. Freeze interfaces, then build in parallel.
3. Measure each supported type on this PC (RTX 4070 Ti, 3440x1440 at 125 percent scale) and write the final report.

Risks: Media Foundation memory with 3440x1440 sources; WebM codec availability; provider terms; Windows 11 hiding the tray icon in the overflow area (the user pins it once).

## Environment

Build and measure on the user's Windows PC through a PowerShell the assistant drives with the user's permission. The assistant's own shell is Linux and cannot compile the Windows app.

## Left to the builder

Exact Media Foundation path (media engine or source reader), pipe security descriptor, tray icon artwork (reuse the Seetun mark), default playlist interval.
