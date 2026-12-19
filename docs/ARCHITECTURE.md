# Architecture

```
crates/
  seetun-core/        no interface code, covered by tests
    src/source.rs     plugin format and search
    src/library.rs    downloads and credit files
    src/local.rs      library folders, moving and renaming
    src/config.rs     settings and theme
    src/http.rs       all network access
    sources/          bundled sources (TOML)
  seetun/             desktop app
    ui/               interface, written in Slint
    src/main.rs       startup and shared state
    src/discover.rs   search, preview, download, set wallpaper
    src/shelf.rs      library and favorites
    src/panel.rs      settings screen and side menu
    src/gallery.rs    justified layout
    src/pictures.rs   background image loading and thumbnail cache
    src/prefs.rs      choices made inside the app (state.toml)
    src/settings.rs   theme and source choices (settings.toml)
    src/update.rs     automatic updates
    src/platform/     operating system specific code (windows, linux, macos)
    src/changelog.rs  reads CHANGELOG.md for the update card and Settings
plugins/example.toml  template for new sources
```

## How a search works

1. `discover.rs` builds a `Query` from the text, category, color and size.
2. A background thread asks each enabled `Source`.
3. The results go back to the window thread and `gallery.rs` arranges them.
4. `pictures.rs` fills the tiles as the small images arrive.

The window thread never does network or file downloads.

## Where to make changes

| Goal | File |
| --- | --- |
| Add a source | a new TOML file, see [PLUGINS.md](PLUGINS.md) |
| Change the layout | the matching file in `crates/seetun/ui/` |
| Add a setting | `crates/seetun-core/src/config.rs` |
| Support another system or desktop | `crates/seetun/src/platform/` has `windows.rs`, `linux.rs` and `macos.rs`; add a module with the same functions |
| Change what the update card and Settings, Changelog show | `CHANGELOG.md` (one `## version - date` block per release; a test requires the current version to be listed) |

## Before sending a change

```
cargo fmt
cargo clippy --workspace --all-targets
cargo test --workspace
```
