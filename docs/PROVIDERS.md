# Live wallpaper providers

What was checked before adding a source of live wallpapers. A source is added only
when the site has an official way for applications to search and download, and its
terms allow it. The one exception is MotionBgs, below.

Checked on 2026-12-20. Terms change, so each entry lists the page that was read.

| Provider | Official API | Decision |
| --- | --- | --- |
| Danbooru (anime and game videos) | Yes, public, no key | Shipped, on by default |
| NASA Image and Video Library | Yes, public | Shipped, off by default |
| Wikimedia Commons (videos) | Yes, public | Shipped, off by default |
| Pixabay (videos) | Yes, free key | Shipped, needs your own key |
| Wallhaven (images) | Yes (already bundled) | Not for live wallpapers: images only |
| MotionBgs | No | Shipped, on by default: reads its public pages (robots.txt allows it), one page per search, with credit and link. To be removed if the site asks |
| Wallsflow | No | Not integrated: scripted requests get 403 and robots.txt disallows its search and download paths. Shown as a recommendation; download in a browser and import |
| Wallper | No | Not integrated: it is an iPhone app with no web catalog |

## Danbooru: shipped

- Read: <https://danbooru.donmai.us/wiki_pages/help:api>.
- Method: `GET https://danbooru.donmai.us/posts.json?tags=video rating:g ratio:>1.2 {tag}`.
  Anonymous use allows two real tags, so Seetun sends one search word (spaces become `_`)
  plus the `video`, `rating:g` (safe) and landscape filters. Only mp4 and webm are kept.
- Terms: each video belongs to its artist. Seetun keeps the artist and the Danbooru page
  with every download and shows them as credit. Use is for your own desktop, with credit.
- Limits: some videos use codecs that Windows cannot decode; the player says so.

## NASA Image and Video Library: shipped, off by default

- Read: <https://images.nasa.gov/docs/images.nasa.gov_api_docs.pdf> and
  <https://www.nasa.gov/nasa-brand-center/images-and-media/>.
- Method: `GET https://images-api.nasa.gov/search?media_type=video`. No key was needed
  in the checks. The video is `https://images-assets.nasa.gov/video/{id}/{id}~medium.mp4`
  (checked: 200 and `video/mp4`; `~orig.mp4` answers 403, so it is not used).
- Terms: NASA media is generally not subject to copyright in the United States, with
  a few items that include third-party material, and it may not be used to suggest
  NASA endorses something. Seetun shows the source and the NASA page of each video.
- Limits found: the API does not return size or duration, and `medium` files vary a
  lot (one of the first results was 277 MB), so downloads are streamed and capped at 500 MB.

## Wikimedia Commons videos: shipped (off by default)

- Read: <https://www.mediawiki.org/wiki/API:Search> and the answers of the API itself.
- Method: the same search API as the bundled image source, restricted to `video/webm`.
  Each result has size, duration, the author and the license of the file.
- Terms: every file has its own free license (for example CC BY 3.0), shown in the
  credit; the author and the page are saved next to the video.
- Limits found: files can be very large (one result was 422 MB), the search server
  sometimes answers "too busy" (Seetun shows that message), and WebM needs the VP9
  decoder that Windows 11 includes.

## Pixabay videos: shipped (needs your key)

- Read: <https://pixabay.com/api/docs/>.
- Method: `GET https://pixabay.com/api/videos/?key=...`, free key shown after signing in.
  Seetun uses the 1080p (`medium`) file.
- Terms found: show where videos come from (the credit does), cache searches for 24
  hours, no mass or systematic downloads (Seetun downloads only what you click),
  100 requests per minute per key.
- The test data is written from the documentation, not from a real answer, because it
  needs a key. The first real search will show if anything differs.

## MotionBgs: not integrated

- Read: <https://motionbgs.com/> (footer and links).
- No API and no terms of use or download license on the page, only a ban on copying
  the site's text and design. Reading its pages automatically would be scraping, so
  it is not done. You can download a video there yourself and import it in the Live library.

## Wallsflow: not integrated

- Read: <https://wallsflow.com/> and <https://wallsflow.com/terms-and-conditions.html>.
- Free for personal non-commercial use, no API, and the terms do not cover apps that
  fetch its content. Not integrated for the same reason. Importing your own downloads works.

## Wallper: not integrated

- Read: <https://wallper.app/legal/terms>.
- A macOS app with no public API. Its terms forbid redistributing or copying its
  content outside the service.

## Adding another provider

Write a plugin ([PLUGINS.md](PLUGINS.md)) only for a site with an official API that
allows applications. Put the pages you read and your decision here.
`scripts/provider-check.ps1` runs a real search and a real download for the providers
that need no key.

## MotionBgs: shipped

- Pages read: `https://motionbgs.com/search?q=...` (or the tag page it redirects to) and the file at `/dl/4k/<id>/` or `/dl/hd/<id>/`, only when you search or download.
- The site's terms page does not state a license for the wallpapers; its DMCA page says the art is fan-made and does not name an owner per file. Seetun therefore labels every file "belongs to its creators, personal use, with credit" and keeps the link to the MotionBgs page in the credit file.
- This reader depends on the layout of the site. If the site changes, the source returns nothing until the reader is updated. Turn it off or remove it in Settings.

## Removed from the bundle

Danbooru, Wikimedia Commons (images and video), NASA and Pixabay video no longer ship with Seetun. Their TOML files live in `crates/seetun-core/tests/data/sources/` as plugin examples: copy one into the plugins folder (or drop it on the window) to use it again.

## LiveWallpapers4Free

Built-in reader (`parser = "lw4f"`). It uses the site's public WordPress REST API (`/wp-json/wp/v2/posts`) and the `/download/<id>/` link of each size, the same link its Download button uses. `robots.txt` allows both; only `/dlm_uploads/` is closed, and it is not requested. HEAD requests to `/download/` answer with HTML, so only GET is used. The size shown follows the Size filter (4K by default).

## WallpaperWaifu

Not integrated. Its `robots.txt` allows crawling, and its footer says images are for personal, non-commercial use, but its Download button hides the file address in a script (`data-url` holds an encoded value, the link is marked `sponsored`). Reading that would mean getting around how the site chooses to serve its files, so it stays in "More places" for the browser.
