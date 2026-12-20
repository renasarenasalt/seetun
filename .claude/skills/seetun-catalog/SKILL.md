---
name: seetun-catalog
description: Online wallpaper providers, downloads, credits and caching in seetun-core (source TOML files, library.rs, http.rs). Use when adding or changing a provider or the download code.
---

# Seetun catalog

- A provider is one TOML file, no code, https only (`docs/PLUGINS.md`). Video providers set `kind = "video"`.
- Ship a provider only if its terms allow an application to search and download. Record the decision, date and reason in `docs/PROVIDERS.md`. Never scrape a site that does not allow it.
- Every download writes a `.credit.txt` (source, author, license, page) next to the file.
- Downloads stream to `<name>.part` and are renamed when complete; a failure leaves no `.part` file.
- All network access goes through `seetun_core::http::Http`.
- Test each provider with a saved JSON fixture in `crates/seetun-core/tests/data`.
