# Seetun

An open source wallpaper manager for anime and game fans, written in Rust.

Seetun searches several wallpaper sources, shows the results without stretching
or cropping them, and sets the wallpaper on the monitor you choose.

Made by [renas](https://github.com/renasarenasalt).

![Discover screen](docs/images/discover.png)

## Features

- Justified gallery that keeps every wallpaper's aspect ratio, with four zoom levels
- Anime, games, minimalist and all categories, free text search and color filters
- Automatic monitor detection, with a manual choice of size and screen
- Preview, download with a credit file, and set as wallpaper
- Library with folders, drag and drop, renaming, favorites and star ratings
- Sources can be switched on and off, and new ones added with a plugin file
- Offline mode, shuffle, start with Windows and automatic updates

| Library | Settings |
| --- | --- |
| ![Library](docs/images/library.png) | ![Sources](docs/images/sources.png) |

The pictures in these screenshots are generated placeholders, not real wallpapers.

## Status

Early work. Windows comes first; Linux and macOS are planned.

| Part | State |
| --- | --- |
| Interface, library, favorites, ratings | Tested on Linux with sample data |
| Search on Wallhaven and Wikimedia Commons | Written, not yet tried on the live sites |
| Set wallpaper, slideshow folder, start with Windows, folder picker, self update | Written for Windows, not yet tried |
| Wallpapers.com and Wallpaper Abyss | Listed, not connected yet |
| Added web pages | The link is saved; searching one needs a plugin |

## Install on Windows

Open PowerShell (not as administrator) and run:

```powershell
irm https://raw.githubusercontent.com/renasarenasalt/seetun/main/install.ps1 | iex
```

The script downloads the latest release, checks it, installs it in
`%LOCALAPPDATA%\Programs\Seetun`, adds that folder to your PATH and creates a
Start Menu shortcut. Open Seetun from the Start Menu or type `seetun`.

Run the same command again to update. You can read the script first:
[install.ps1](install.ps1).

The program is not code signed yet, so Windows may warn you the first time.

To remove it (your downloads and settings are kept):

```powershell
irm https://raw.githubusercontent.com/renasarenasalt/seetun/main/uninstall.ps1 | iex
```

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
