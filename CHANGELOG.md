# Changelog

Newest first. Seetun shows the changes of a new version once after an update, and keeps this list in Settings, Changelog.

## Unreleased
- Live wallpapers: MP4, WebM and GIF videos play behind the desktop icons, on one or every monitor, through a small background player (`seetun-live`) with a tray icon.
- New Display screen: what each monitor shows, switch between static and live, pause, resume, 30 or 60 FPS.
- New My Live screen: your videos in folders, with order, stars, drag and drop, and a slideshow of a folder.
- New Live Wallpapers screen: search anime and game loops from Danbooru (safe rating, landscape videos) with quick topic buttons, plus Wikimedia Commons, NASA and Pixabay (with your key) if you turn them on in Settings. Filter by size, preview, download and apply.
- Preview: play any live wallpaper in a small window before you use it, from the catalog or My Live (double click or the eye button).
- The screen that wallpapers go to is chosen on the Display screen, and the buttons at the top right of Library, Favorites and My Live now have names.
- My Live: set how often the slideshow changes and whether it shuffles, on the Display screen.
- The player pauses by itself on a locked screen, a full screen app, a maximized window over it, or battery, and frees its memory while paused.
- A minimized Seetun stops loading and gives its memory back.
- New provider MotionBgs: fan-made anime, game and nature live wallpapers in 4K and HD, with credit and a link to each page. Wallsflow is listed as a recommendation (it does not allow apps to fetch from it).
- Seetun now ships only Wallhaven (images) and MotionBgs (live). Danbooru, Wikimedia Commons, NASA and Pixabay were removed; they still work as plugins.
- New source: LiveWallpapers4Free (public API, 4K and ultrawide MP4 files, with credit). WallpaperWaifu is not integrated: its download link is hidden behind a script.
- Live Wallpapers filters are dropdowns; Display sits next to Settings; the Settings plugin list no longer shows false remove prompts.
- Video providers are plugins like the image ones; see docs/PROVIDERS.md.

## 0.4.1 - 2026-12-19
- macOS: the window uses Liquid Glass (Clear, Balanced or Frosted, in Settings, Appearance).
- macOS: the top bar is the title bar, with the traffic lights centered on it, and the native menu bar next to the Apple menu.
- Library and Favorites: apply the folder, change its location and open it in the file manager from icons at the top right.
- macOS: a Library folder can be used as the wallpaper folder, changing every half hour.
- Names follow the system: Finder, Open at login and Wallpaper settings on macOS instead of the Windows ones.

## 0.4.0 - 2026-12-19
- New logo: the "e" of Seetun as an eye. New app icon, in-app mark and banner.
- The mark in the top bar blinks while Seetun looks for new pages.
- A short welcome on the first start explains what Seetun is for, with searches to try.
- Changelog: what changed is shown once after each update, and the full history lives in Settings.
- Seetun now runs on macOS and Linux, with the same Discover, Library and Favorites.
- Installers and uninstallers for Windows, macOS and Linux.

## 0.3.0 - 2026-12-16
- Four ways to browse Discover, chosen from the switch at the top right: Stack, Vertical, Feed (up to three columns) and List. The choice is remembered.
- Every zoom level copes with any number of results and any window size.

## 0.2.11 - 2026-12-16
- Rounded corners and a shadow on Windows 11.
- Faster paging when zoomed in, still under the limit of the sources.

## 0.2.10 - 2026-12-16
- Fixes a crash on startup introduced in 0.2.9.

## 0.2.9 - 2026-12-16
- Action bars on wallpaper cards stay centered at the bottom of the card (by @punkyyy01).
- Farthest zoom no longer cuts off the top and bottom rows.

## 0.2.8 - 2026-12-15
- One top bar that is also the title bar: drag it to move, double click to maximize, resize from any edge.
- The options bar of a wallpaper no longer lingers or flickers while moving between wallpapers.

## 0.2.7 - 2026-12-15
- Drag the gallery with the mouse to move between wallpapers.
- Fixes "http status: 429" from Wallhaven: searches are paced below its limit.
- Color searches keep only pictures that really have the chosen color, best first.
- Faster loading when zoomed out.

## 0.2.5 - 2026-12-15
- More accurate color search and faster loading when zoomed out.
- Only one options bar at a time.

## 0.2.4 - 2026-12-15
- Smoother zoom with lighter tiles and fewer redraws.
- The options bar shows on any hovered wallpaper and follows the mouse.
- AMOLED finds black-background wallpapers.

## 0.2.3 - 2026-12-15
- AMOLED search button, slide animations, pinned searches can be toggled, and "All" is the default category.

## 0.2.2 - 2026-12-15
- New logo and icon, AMOLED switch, delete from the Library, one window only and lower memory use when idle.

## 0.2.1 - 2026-12-15
- Folders in the Library can be renamed, lower memory use and smoother sliding.

## 0.2.0 - 2026-12-15
- Redesigned interface with a side menu, justified gallery and full preview.
- Color filters, pinned searches, Library with folders, Favorites with stars, offline mode and automatic updates.

## 0.1.0 - 2026-12-15
- First public version: Wallhaven and Wikimedia Commons, results filtered by resolution, preview with credit, download and set wallpaper per monitor on Windows.
