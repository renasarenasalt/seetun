<p align="center">
  <a href="https://github.com/renasarenasalt/cardomen"><img src="docs/images/app-cardomen.png" alt="Cardomen" width="64" height="64"></a>
&nbsp;&nbsp;
  <a href="https://github.com/renasarenasalt/seetun"><img src="docs/images/app-seetun.png" alt="Seetun" width="64" height="64"></a>
&nbsp;&nbsp;
  <a href="https://ko-fi.com/renasarenas"><img src="docs/images/app-kofi.png" alt="Ko-fi" width="64" height="64"></a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/banner-dark.png">
    <img alt="Seetun" src="docs/images/banner-light.png" width="100%">
  </picture>
</p>

An open source wallpaper manager for anime and game fans, written in Rust.

Seetun searches several wallpaper sources, shows the results without stretching
or cropping them, and sets the wallpaper on the monitor you choose.

Made by [renas](https://github.com/renasarenasalt).

![Seetun](docs/images/main.png)

## Features

- Justified gallery that keeps every wallpaper's aspect ratio, with four zoom levels
- Four ways to browse: stack, vertical, feed (up to three columns) and list
- Anime, games, minimalist and all categories, free text search, color filters and an AMOLED switch
- Automatic monitor detection, with a manual choice of size and screen
- Preview, download with a credit file, and set as wallpaper
- Library with folders, drag and drop, renaming, favorites and star ratings
- Sources can be switched on and off, and new ones added with a plugin file
- Live wallpapers: MP4 and WebM videos behind your desktop icons, on one or every monitor, with playlists, a slideshow and automatic pausing (Windows; experimental on Linux)
- Light, dark and automatic themes, in English or Spanish
- Offline mode, shuffle, start with the system and automatic updates

The wallpapers in these screenshots belong to their authors.

## Status

Version 1.0. Windows is the most tested. Linux and macOS are built and checked automatically on every change, but have had little testing on real machines.

![Library](docs/images/library.png)

| Part | State |
| --- | --- |
| Interface, search, library, favorites, ratings | Working on Windows, Linux and macOS |
| Set wallpaper, start with the system | Windows, Linux (GNOME, KDE, XFCE, Cinnamon, MATE, `feh`, `swww`) and macOS |
| Slideshow folder | Windows only |
| Live wallpapers | Windows. Linux is experimental: it needs `mpvpaper` (Wayland) or `mpv` (X11), has no tray icon and does not pause for full screen apps. macOS is experimental and written without a Mac at hand: it draws the video behind the icons with AVFoundation, has no menu bar icon, ignores the frame rate setting and does not pause for full screen apps; video pictures in the library need `ffmpeg` |
| Self update | Windows and Linux. On macOS, install the new disk image |
| Wallpapers.com and Wallpaper Abyss | Listed, not connected yet |
| Added links | A plugin file or a WordPress site, in Settings, Sources |

## Install

### Windows

Download `seetun-setup.exe` from the [latest release](https://github.com/renasarenasalt/seetun/releases/latest) and run it. It installs for your user only, adds a Start Menu entry and an uninstaller (Settings, Apps). Your downloads and settings are kept when you remove it.

Or from PowerShell (not as administrator):

```powershell
irm https://raw.githubusercontent.com/renasarenasalt/seetun/main/install.ps1 | iex
```

To remove what the script installed:

```powershell
irm https://raw.githubusercontent.com/renasarenasalt/seetun/main/uninstall.ps1 | iex
```

The program is not code signed yet, so Windows may warn you the first time.

### Linux (x86_64)

```sh
curl -fsSL https://raw.githubusercontent.com/renasarenasalt/seetun/main/install.sh | sh
```

Installs `~/.local/bin/seetun` with a menu entry and icon. Setting the wallpaper uses the tools of your desktop (`gsettings`, `plasma-apply-wallpaperimage`, `xfconf-query`) or `feh` / `swww` on a window manager. Folder picking uses `zenity` or `kdialog`.

```sh
curl -fsSL https://raw.githubusercontent.com/renasarenasalt/seetun/main/uninstall.sh | sh
```

### macOS (Apple silicon)

Download `Seetun-macos-arm64.dmg` from the latest release and drag Seetun to Applications, or run the same `install.sh` line as on Linux. The app is not notarized yet: the first time, open it with right click, Open. `uninstall.sh` removes it.

Read any script before running it: [install.ps1](install.ps1), [install.sh](install.sh), [uninstall.sh](uninstall.sh).

## Build from source

1. Install Rust from <https://rustup.rs>. On Windows, accept the Visual Studio
   build tools when the installer asks.
2. Run:

```
git clone https://github.com/renasarenasalt/seetun
cd seetun
cargo run --release
```

On Linux you also need the fontconfig development package. The app builds and
searches there, but cannot set the wallpaper yet.

## Use

Type a search and press Enter. In automatic mode Seetun only returns images at
least as large as your monitor; choose another size from the list at the top
right. Point at a wallpaper to rate, preview, download or set it. To change
which screen receives the wallpaper, click the display name at the bottom of
the side menu.

Downloads are saved in `Pictures/Seetun/Downloads`, each with a `.credit.txt`
file. You can also drag your own images into the window.

## Documentation

- [Customizing](docs/CUSTOMIZING.md): settings, colors, API keys
- [Plugins](docs/PLUGINS.md): add your own wallpaper source
- [Architecture](docs/ARCHITECTURE.md): where to change the code

## Sources and copyright

Seetun does not own or host any image. Wallpapers belong to their authors, and
each one is shown with its source and a link to its page. Use them according to
the license stated by the source, normally for personal use only.

Seetun only includes sources that offer a public API. It does not scrape sites
whose terms forbid automated access.

## License

[GPL-3.0-or-later](LICENSE). The interface uses [Slint](https://slint.dev)
under its GPL license option.
