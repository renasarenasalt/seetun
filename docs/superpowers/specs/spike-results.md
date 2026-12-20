# Spike results (2026-12-20)

PC: Ryzen 5 9600X, RTX 4070 Ti, one monitor 3440x1440 at 125 percent. Windows 11.
Player: `seetun-live` spike, Media Foundation media engine in frame server mode (D3D11 device with video support, flip-model swap chain on a child of WorkerW), muted, looping, 30 FPS cap. Source: H.264 3440x1440, 30 fps, 20 s, loops. Measured with `scripts/measure.ps1`, 30 s after 8 s of warm-up, release build.

| Run (30 s sampled) | Private bytes (commit) | Private working set | Working set | GPU dedicated | CPU |
| --- | --- | --- | --- | --- | --- |
| No trimming | avg 127.5, max 197.6 MB | avg 64.6, max 143.3 MB | avg 119.3 MB | 223.8 MB | 0.2 % |
| Working set trimmed every 3 s | avg 124.4, max 188.1 MB | avg 4.2, max 4.5 MB | avg 25.3 MB | 223.8 MB | 0.2 % |

Frame pacing: 29.9 fps measured over 45 s once a 1 ms timer period and an absolute schedule were used (21 fps with a plain SetTimer).

## What the numbers say

- "RAM" depends on what is counted. Task Manager shows the private working set: 65 MB on average without any trick (gate of 50 MB not met) and about 4 MB when unused pages are returned to Windows every few seconds (`SetProcessWorkingSetSize`, already used by Seetun as `trim_memory`).
- Private bytes (memory committed by the process, mostly the graphics driver and Media Foundation) stay around 125 MB on average with spikes near 190 MB. Trimming does not reduce it.
- GPU dedicated memory is 224 MB at 3440x1440, not counted in RAM.
- At the loop point the engine rebuilds its pipeline: commit doubles for about 10 s. To be handled in Task 4 (manual loop or seek instead of the engine's loop flag).

## Frame-Rust on the same PC, same script (static wallpaper active, idle)

| Process | Private bytes | Private working set | CPU |
| --- | --- | --- | --- |
| frame-rust.exe (interface) | 13.5 MB | 3.1 MB | about 8 % of total CPU while idle |
| frame-tools.exe (renderer) | 4.7 MB | 1.7 MB | 0 % |

Its renderer showed a static image, so its low numbers are not comparable with video playback.

## Task 4 results: resident `seetun-live` (release build, same video, 30 fps, working set trimmed every 3 s)

| State | Private bytes | Private working set | GPU dedicated | CPU |
| --- | --- | --- | --- | --- |
| Playing (30 s) | avg 139, max 203 MB | avg 20.5 MB, max 105 MB (peaks after the loop point) | 233 MB | 0.2 % |
| Paused by the user (frame kept) | 115 MB | avg 4.2 MB | 233 MB | 0 % |
| Hidden by a maximized window (decoder released) | 11 MB | 0.1 MB | 0 MB | 0 % |
| Back to playing after the window closes (8 s) | avg 212, max 272 MB (reopen peak) | avg 10.4 MB | 224 MB | 0.2 % |

Behaviour verified on this PC: a second launch exits (1 process), a zero-byte `.mp4` returns an error and the old video keeps playing, settings are restored on start, a maximized window pauses with `Paused(Covered)` and playback comes back within 2 s, an Explorer restart rebuilds the windows, Quit through the pipe exits and removes the icon.

Manual loop (seek to 0 when the video ends) does not remove the commit peak near the loop point. Left for the performance option, together with: lower resolution swap chain, release GPU textures when paused by the user, prefer 1080p videos.
