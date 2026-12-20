# Live wallpaper formats: what works and what does not

Measured on this PC (3440x1440 monitor, Windows 11, Media Foundation player in `seetun-live`).

| Type | Status | Notes |
| --- | --- | --- |
| MP4 (H.264) | Works | Main path. 1080p60 and 3440x1440 30 fps tested. |
| WebM (VP9) | Works | Tested with a VP9 clip. Needs the Windows VP9 decoder (built in on current Windows 11). |
| GIF | Thumbnails and import yes, playback not tested | Media Foundation does not play GIF; playing it needs a frame loop in the player. Not built. |
| Wallpaper Engine scenes | Not supported | Scenes are a proprietary engine (packages, shaders, scripts). No honest way to promise compatibility. Video-type Wallpaper Engine items that are plain MP4/WebM files can be imported. |
| Live2D | Not supported | Needs the Cubism SDK (separate license) and an interactive renderer. |
| Web (HTML) wallpapers | Not built | Would need an embedded WebView2 host per monitor, about 100+ MB of RAM, which breaks the memory goal. |
| App windows as wallpaper | Not built | Possible by reparenting a window under WorkerW, but fragile and out of scope. |

Decision: native video only, with the lowest memory. The other types are listed so the limits are clear, not promised.
