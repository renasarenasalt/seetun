---
name: seetun-performance
description: Measure and reduce memory, CPU and GPU use of Seetun and seetun-live, and manage what stays alive when the window is hidden. Use for benchmarks, leaks and lifecycle rules.
---

# Seetun performance

- Always measure with `scripts/measure.ps1 -Process <name> -Seconds 60`. Report private bytes, working set and GPU dedicated memory separately, for `seetun-live` alone, `seetun` alone and both.
- Target: `seetun-live` under 50 MB private working set during 30 FPS MP4 playback.
- Hidden or minimized UI: stop search, catalog refresh, thumbnail generation and update checks; drop the image cache; call `platform::trim_memory()`. On restore resume them. The wallpaper is never touched.
- Fullscreen, locked, covered or battery saver: pause and release the decoder (`seetun_core::live::decide` says when).
- Quoted numbers from other projects are not targets until the same split is known.
