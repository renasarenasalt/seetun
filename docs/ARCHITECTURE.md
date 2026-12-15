# Architecture

```
crates/
  seetun-core/        no interface code, covered by tests
    src/source.rs     plugin format and search
    src/library.rs    downloads and credit files
    src/config.rs     settings and theme
    src/http.rs       all network access
    sources/          bundled sources (TOML)
  seetun/             desktop app
    ui/               interface, written in Slint
    src/main.rs       connects the interface with seetun-core
    src/thumbnails.rs background image loading
    src/settings.rs   theme and source choices
    src/platform/     operating system specific code
plugins/example.toml  template for new sources
```

## How a search works

1. `main.rs` builds a `Query` from the search text and the chosen size.
2. A background thread asks each enabled `Source`.
3. The results go back to the window thread, which adds one tile per result.
4. `thumbnails.rs` fills the tiles as the small images arrive.

The window thread never does network or file downloads.

## Where to make changes

| Goal | File |
| --- | --- |
| Add a source | a new TOML file, see [PLUGINS.md](PLUGINS.md) |
| Change the layout | `crates/seetun/ui/app.slint` |
| Add a setting | `crates/seetun-core/src/config.rs` |
| Support Linux or macOS wallpapers | a new module in `crates/seetun/src/platform/` |

## Before sending a change

```
cargo fmt
cargo clippy --all-targets
cargo test
```
