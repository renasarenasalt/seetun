# Customizing Seetun

Everything lives in one folder. Open it from **Sources > Open settings folder**.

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

[theme]
background = "#0e0e10"   # window
panel = "#161618"        # grid and side panel
text = "#f0eee9"
muted = "#97999b"        # secondary text
accent = "#f0eee9"       # main buttons and tile outline
radius = 14.0            # corner roundness, 0 to 40
tile_width = 280.0       # preferred tile width, 160 to 640
```

If the file has a mistake, Seetun starts with the defaults, shows the error at
the bottom of the window and leaves your file as it is.

## Changing the look further

The interface is in `crates/seetun/ui/`. `app.slint` is the window,
`widgets.slint` holds the buttons and `theme.slint` the shared values. The
[Slint documentation](https://slint.dev/docs) explains the language.
