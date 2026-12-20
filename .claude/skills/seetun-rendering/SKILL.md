---
name: seetun-rendering
description: Work on seetun-live, the resident process that draws video wallpapers behind the Windows desktop icons (WorkerW, Media Foundation, tray, pipe). Use for any change in crates/seetun-live.
---

# Seetun rendering

Owns `crates/seetun-live`. No UI toolkit in this crate: Win32 and Media Foundation through the `windows` crate only.

- One wallpaper window per monitor, child of the desktop's WorkerW window. Recreate windows on `WM_DISPLAYCHANGE` and on the `TaskbarCreated` message (Explorer restart).
- Pause releases the decoder and textures but remembers the position. Resume must not reload from zero.
- A bad or unsupported file returns `Response::Error` and keeps the current wallpaper playing.
- Exactly one instance (mutex `Local\SeetunLiveSingleInstance`). Quit from the tray destroys every wallpaper window.
- Messages and settings come from `seetun_core::live`. Never change them here; ask for an interface change first (see seetun-integration).
- Memory target: under 50 MB private working set at 30 FPS. Check with `scripts/measure.ps1` after any change to `player.rs`.
