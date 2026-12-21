# Customizing Seetun

Everything lives in one folder. To open its `plugins` folder, use **Settings > Sources > Install plugin**.

| System | Folder |
| --- | --- |
| Windows | `%APPDATA%\Seetun\config` |
| Linux | `~/.config/seetun` |
| macOS | `~/Library/Application Support/Seetun` |

It contains `settings.toml` and a `plugins` folder. Close Seetun before editing
`settings.toml`, and start it again to apply the changes. When you switch a
source in the app, the file is rewritten and your own comments are removed.

## settings.toml

```toml
# Where downloads go. Leave empty for Pictures/Seetun.
# Single quotes keep Windows backslashes as they are.
download_dir = 'D:\Wallpapers'

# Turn sources on or off by id. The app writes this for you.
[sources]
wallhaven = true
wikimedia-commons = false

# API keys for sources that need one, by source id.
# This file is plain text: do not share it once it holds a key.
[keys]
# my-source = "your-key"

# Leave a value out to keep the design's own. These colors are the dark theme:
# the light theme keeps its own colors.
[theme]
background = "#0e0e10"   # window
panel = "#161618"        # main panel
text = "#f0eee9"
muted = "#97999b"        # secondary text
accent = "#f0eee9"       # selected wallpaper and menu entry
radius = 14.0            # corner roundness of wallpapers, up to 40
```

If the file has a mistake, Seetun starts with the defaults, shows the error at
the bottom of the window and leaves your file as it is.

## Changing the look further

Choices made inside the app (welcome text, ratings, pinned searches and colors)
are kept in `state.toml` in the same folder.

The interface is in `crates/seetun/ui/`, one file per part of the window.
`widgets.slint` holds the buttons and `theme.slint` the shared values. The
[Slint documentation](https://slint.dev/docs) explains the language.
