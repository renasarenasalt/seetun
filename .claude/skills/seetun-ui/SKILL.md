---
name: seetun-ui
description: Slint interface and window logic of Seetun (Display, Live library, Live Wallpapers tabs, sidebar, state). Use for any change in crates/seetun/ui or crates/seetun/src.
---

# Seetun UI

- Keep the current look; rework only the screens that need it.
- Network and file work never run on the window thread; results return with `invoke_from_event_loop`.
- The Live library mirrors Library: folders, Automatic and Manual order, drag to reorder, drop on a folder to move, stars. `Live` is never listed as a Library folder.
- The UI talks to the player only through `crates/seetun/src/live.rs` (`Client`). The window can close at any time without stopping the wallpaper.
- Hidden or minimized: background jobs wait (`App::when_visible`).
- Docs without emojis, simple comments.
