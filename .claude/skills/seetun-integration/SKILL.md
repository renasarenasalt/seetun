---
name: seetun-integration
description: Cross-crate interfaces, regression testing, installer and the final report for Seetun live wallpapers. Use before changing shared interfaces or when validating a release candidate.
---

# Seetun integration

- Shared interfaces: `seetun_core::live` (messages, settings, playlists), the provider format (`source.rs`) and `live.toml`. Changing one needs a plan note and updates to every crate that uses it.
- Before finishing any task: `cargo fmt`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`.
- Static features must keep working: Discover, Library, Favorites, set wallpaper per monitor, Windows slideshow folder.
- Local build and install only. Nothing is pushed, tagged or published.
- Final report: `docs/LIVE-REPORT.md` with what works, what does not, measured memory, limits, dependencies and licenses.
