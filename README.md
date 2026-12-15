# Seetun

An open source wallpaper manager for anime and game fans, written in Rust.

Seetun searches several wallpaper sources, shows the results without stretching
or cropping them, and sets the wallpaper on the monitor you choose.

Made by [renas](https://github.com/renasarenasalt).

## Status

Early work. Windows comes first; Linux and macOS are planned.

| Feature | State |
| --- | --- |
| Search from Wallhaven and Wikimedia Commons | Written, not yet tried on the live sites |
| Preview with credit information | Working |
| Download with a credit file | Working |
| Monitor detection and set wallpaper per monitor | Written for Windows, not yet tried |
| Source plugins and theme settings | Working |
| Library, folders, favorites and ratings | Planned |
| Color search, saved searches, offline mode | Planned |
| Automatic updates | Planned |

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

Type a search and press Enter. Seetun only returns images at least as large as
your monitor; choose another size from the list next to the search field. Click
a result to preview it, then download it or set it as your wallpaper.

Downloads are saved in `Pictures/Seetun`, each with a `.credit.txt` file.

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
