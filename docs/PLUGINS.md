# Writing a source plugin

A plugin is one TOML file that describes a JSON search API. It contains no code,
so installing one cannot run anything on your computer.

Copy [`plugins/example.toml`](../plugins/example.toml) into the `plugins` folder
(see [Customizing](CUSTOMIZING.md)), edit it and restart Seetun.

Before you start, read the site's terms. Only write plugins for sites that allow
applications to search and download their images.

## Adding a source from a link

In Settings, Sources, paste an address and press Add. Two kinds work:

- A link to a plugin file (`.toml`, https only, 64 KB at most). A GitHub `blob`
  link is turned into the raw file. Seetun checks the file like any other plugin
  before it installs it.
- The address of a WordPress site (its root, such as `https://example.com`).
  Seetun checks the site's `robots.txt`, and only if it allows `/wp-json/` reads
  the public feed of posts (`/wp-json/wp/v2/posts`) for images (jpg, png, webp)
  or videos (mp4, webm) that are linked directly in the posts. It then writes a
  plugin with `parser = "wordpress"` for you. A site whose files sit behind
  buttons or scripts is refused with an explanation, and sites in a subfolder
  are not supported.

Only add sites whose terms allow downloading.

## Fields

| Field | Required | Meaning |
| --- | --- | --- |
| `id` | yes | Unique; lowercase letters, digits and dashes |
| `name` | yes | Name shown in the app |
| `description` | no | Short line shown under the name |
| `enabled_by_default` | no | On before the user chooses; default `false` |
| `search.url` | yes | API address, `https` only |
| `search.page_size` | no | Results per page, used for `{offset}`; default 24 |
| `search.params` | no | Query parameters sent with the request |
| `search.categories` | no | Parameters that replace `params` for `anime`, `games`, `minimalist` or `all` |
| `search.colors` | no | Colors the site can filter by, as `rrggbb` |
| `response.items` | yes | JSON pointer to the list of results |
| `response.license` | no | License shown when a result has none |
| `response.fields.id` | yes | Unique id of a result |
| `response.fields.preview` | yes | Small image address |
| `response.fields.image` | yes | Full size image address |
| `response.fields.page` | yes | Web page of the image, used for credit |
| `response.fields.width`, `height` | no | Size in pixels |
| `response.fields.author`, `license` | no | Credit information |

## Placeholders

Use these inside `search.params` values:

| Placeholder | Replaced with |
| --- | --- |
| `{query}` | The search text |
| `{page}` | Page number, starting at 1 |
| `{offset}` | `(page - 1) * page_size` |
| `{min_width}`, `{min_height}` | The wanted image size |
| `{color}` | The listed color closest to the chosen one |
| `{key}` | The user's API key from `settings.toml`, under this plugin's id |

A parameter whose value ends up empty is not sent.

## Categories and colors

```toml
[search]
url = "https://example.com/api/search"
colors = ["000000", "cc0000", "0066cc"]

[search.params]
q = "{query}"
color = "{color}"

[search.categories.games]
q = "{query} video games"
```

## JSON pointers

A pointer is a path into the answer. For this answer:

```json
{ "data": [ { "id": "a1", "thumbs": { "large": "https://..." } } ] }
```

`items` is `/data`, and inside each result `id` is `/id` and `preview` is
`/thumbs/large`. A number selects a position in a list: `/images/0/url`.

## Rules

- Results without an id, or whose addresses are not `https`, are skipped.
- Results smaller than the wanted size are skipped.
- A plugin cannot use the id of another source.
- A plugin with a mistake is ignored, and the reason is shown in the app.

The bundled sources in
[`crates/seetun-core/sources`](../crates/seetun-core/sources) are written in the
same format and are good examples.

## Live wallpapers (videos)

A plugin can offer videos instead of images. Add `kind = "video"` at the top of the
file (the default is `image`) and three fields under `[response.fields]`:

| Field | Required | Meaning |
| --- | --- | --- |
| `video` | yes, for `kind = "video"` | JSON pointer to the https address of the MP4 or WebM file |
| `duration` | no | length in seconds |
| `size` | no | size in bytes |

For a video source, `image` is the poster (a still image) and `preview` the small
image shown in the grid. Results whose video address is missing or not https are
skipped. Videos are streamed to disk (never held in memory), limited to 500 MB,
and checked by their content: a file that is not an MP4 or WebM is deleted. Credits
are saved next to the video in a `.credit.txt` file, as for images.
See `plugins/example-video.toml`.
