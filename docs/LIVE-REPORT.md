# Live wallpapers in Seetun: report

Status: built and installed on this PC only. Nothing is published (no push, tag or release).

## What works
- `seetun-live.exe`: resident headless player with tray icon (Open Seetun, Pause, Quit). Quitting from the tray stops the wallpaper. One video window per monitor behind the icons (Media Foundation + Direct3D 11).
- Seetun starts it on demand and talks to it through a named pipe.
- Screens: Display (per monitor static/live, pause, resume, 30/60 FPS), My Live (folders, order, stars, import by drop, slideshow of a folder), Live Wallpapers (NASA, Wikimedia Commons, Pixabay with key; filters; download; apply).
- Pause rules: user, locked screen, full screen app, covered by a maximized window, battery. Locked/fullscreen/covered release the decoder and textures.
- Providers are TOML plugins; terms of each reviewed in `docs/PROVIDERS.md`. Credits are saved next to every download.
- Static features are untouched; Discover shows images only. All tests pass (`cargo test --workspace`).

## Measured (Task Manager "private working set", 30 s)
| Case | Private WS avg | Private bytes | GPU | CPU |
| --- | --- | --- | --- | --- |
| 1080p60 MP4 | 18.7 MB (max 51) | 113 MB | 124 MB | 0.3 % |
| 3440x1440 30 fps MP4 | 5.8 MB | 141 MB | 224 MB | 0.2 % |
| VP9 WebM | 7.3 MB | 87 MB | 90 MB | 0.2 % |
| Paused by a maximized window | 0.1 MB | 11 MB | 0 | 0 |
| Seetun UI minimized | about 6 MB | 155 MB | 40 MB | 0 % |

The goal of under 50 MB is met for the working set only because the player returns unused pages to Windows every 3 s. Without that, the 3440x1440 clip averaged 65 MB. Private bytes (commit) stay above 50 MB; that number is not reduced by trimming.

## Limits
- GPU memory is 90-230 MB depending on resolution. A lower-resolution swap chain or releasing textures on user pause would cut it; left as a later "performance option".
- Loading a video can spike memory to about 200 MB for a moment.
- NASA files vary from 40 to 280 MB, so downloads can be big (500 MB cap).
- Slideshow interval and shuffle exist in settings (`live_interval`, `live_shuffle` in state.toml) but have no screen controls yet; no file picker for import (drag and drop only); the Automatic/Manual toggle in My Live does nothing.
- GIF playback, Wallpaper Engine scenes, Live2D, web and app wallpapers are not built (`docs/LIVE-FORMATS.md`).
- Video wallpapers of the previous Windows slideshow are not touched.

## Dependencies and licensing
Seetun and its parts are GPL-3.0. New dependencies are the `windows` crate (MIT/Apache) and Media Foundation from Windows itself. Provider content keeps its own license and is credited; see `THIRD_PARTY.md` and `docs/PROVIDERS.md`.

## Update: favorites, import, playlists

- Live Wallpapers catalog: star on every card, "Favorites" button shows the saved items (`live-favorites.json` next to `settings.toml`).
- Library videos: "Import videos" opens a file dialog (PowerShell dialog on Windows, zenity/kdialog on Linux, osascript on macOS); drag and drop still works.
- Display: every folder of Library videos is a playlist. Pick one, then "Play playlist" on a monitor card or "Play on all monitors". Interval and shuffle apply.
- Still pending: video player for Linux and macOS (only `seetun-live` for Windows exists), the lower-GPU performance option, a dedicated Playlists screen (mockup exists).
