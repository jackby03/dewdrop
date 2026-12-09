# Library format

Dewdrop is a **local copy of Raindrop.io**: bookmarks with nested collections, tags,
description, highlights and covers, stored in files. The library is a folder you can
copy, read, edit, version with Git or open twenty years from now without this program. Everything
else (search index, sync state, caches, UI state) is derived and
rebuildable.

This document is the normative specification of library **format 2**. The executable
schemas live in [`shared/schemas/`](https://github.com/jackby03/dewdrop/blob/main/shared/schemas).

## Structure

```text
my-library/
  library.json                 library metadata
  collections.json             collection tree
  articles/
    <id>/
      article.json             bookmark metadata (required)
      content.md               readable Markdown text (may be empty)
      original.html            copy of the original HTML (optional)
  assets/
    covers/<id>.jpg            a bookmark's cover (optional)
    favicons/<host-hash>.png   per-domain favicon (optional)
  .dewdrop/                local state, never synced
  .gitignore                   generated and managed by Dewdrop
```

`<id>` is the folder name and the article identifier. It looks like
`20261204T120000Z-3f9a2c1b4d`: a compact UTC timestamp and a hexadecimal suffix
of 6 to 12 digits (older libraries use 6). It sorts
chronologically, is readable and is safe on any filesystem. Identifiers
admit letters, digits, `-`, `_` and `.` (up to 96 characters), but may never start with `.`
nor contain `..` or path separators.

Collection ids look like `c_7f3a2b91` (`c_` plus eight lowercase
hexadecimal digits). They are immutable and depend on neither title nor position.

## `library.json`

Library metadata. It identifies the format and the tool that created it.

```json
{
  "schemaVersion": 2,
  "createdAt": "2026-12-04T12:00:00Z",
  "name": null,
  "generator": "dewdrop/1.0.0"
}
```

| Field           | Type            | Required | Description                               |
| --------------- | --------------- | -------- | ----------------------------------------- |
| `schemaVersion` | integer          | yes          | Library format version (`2`).  |
| `createdAt`     | RFC 3339 string | yes          | When the library was created.             |
| `name`          | string \| null  | no          | Display name; if missing, the path is used. |
| `generator`     | string \| null  | no          | Tool and version that wrote it.    |

A library with a `schemaVersion` higher than supported is rejected with `unsupported`; a
v1 library (no `collections.json`) is migrated automatically when opened (see
[Migration](#migration-v1-v2)).

## `collections.json`

The full collection tree. It is a single file so that reordering or moving a collection is
one atomic write and never leaves half-finished trees behind. UI state (which collection is
expanded, selected or scrolled to) does **not** live here: it is stored in `.dewdrop/ui-state.json`.

```json
{
  "schemaVersion": 1,
  "collections": [
    {
      "id": "c_7f3a2b91",
      "title": "Security",
      "parentId": null,
      "sort": 0,
      "icon": "shield",
      "color": "#e5484d",
      "view": "list",
      "createdAt": "2026-12-05T04:00:00Z",
      "updatedAt": "2026-12-05T04:00:00Z"
    },
    {
      "id": "c_1b9e04da",
      "title": "Hacking",
      "parentId": "c_7f3a2b91",
      "sort": 0,
      "icon": null,
      "color": null,
      "view": "grid",
      "createdAt": "2026-12-05T04:00:00Z",
      "updatedAt": "2026-12-05T04:00:00Z"
    }
  ]
}
```

| Field       | Type            | Required | Description                                                        |
| ----------- | --------------- | -------- | ------------------------------------------------------------------ |
| `schemaVersion` | integer      | yes          | Version of this document (`1`).                                   |
| `id`        | string          | yes          | `c_` + 8 hex; immutable.                                            |
| `title`     | string          | yes          | Display name, 1–200 characters, no control characters.        |
| `parentId`  | string \| null  | yes          | Parent collection; `null` = root.                                     |
| `sort`      | integer          | yes          | Order among siblings, ascending. Renumbered on move.             |
| `icon`      | string \| null  | no          | Bundled icon name or an emoji; at most 32 characters.         |
| `color`     | string \| null  | no          | Accent color `#rrggbb` in lowercase, or `null`.                   |
| `view`      | string \| null  | no          | `list`, `simple`, `grid`, `masonry`; `null` = global view.        |
| `createdAt` | RFC 3339 string | yes          | Creation.                                                           |
| `updatedAt` | RFC 3339 string | yes          | Last modification of the collection.                                |

### Tree rules

- `parentId` must exist and cannot form a cycle. Maximum depth: 32 levels.
- Siblings are ordered by `sort`, then `createdAt`, then `id`. After a move, `sort`
  is rewritten with indexes `0..n-1`; no gaps are used.
- Repeated titles are allowed (identity is the `id`), even among siblings.
- **Unsorted** and **Trash** are not stored here: they are system views.
  A bookmark with no collection (`collectionId: null`) is in Unsorted; one with `trashedAt` is in
  Trash. So there are no special collections to delete, move or duplicate.
- Deleting a collection deletes its subtree. By default its bookmarks (including those in
  subcollections) move to Unsorted; with `strategy=trash` they move to the trash. The UI shows
  the count before confirming.
- Renaming or moving a collection never touches `article.json`: bookmarks point at the `id`.
- If a `collectionId` points at a nonexistent collection (hand-edited file), the index
  treats it as Unsorted and warns; nothing is deleted.

## `article.json`

A bookmark's metadata. It is written **last** on every save: if the process is interrupted,
there is never an `article.json` pointing at a nonexistent `content.md`.

```json
{
  "schemaVersion": 1,
  "id": "20261204T120000Z-3f9a2c",
  "url": "https://example.com/article",
  "title": "Article title",
  "author": null,
  "siteName": "Example",
  "publishedAt": null,
  "savedAt": "2026-12-04T12:00:00Z",
  "updatedAt": "2026-12-05T09:30:00Z",
  "status": "unread",
  "favorite": false,
  "tags": ["rust", "reading"],
  "collectionId": "c_1b9e04da",
  "description": "Short user note for the list.",
  "notes": "Free-form notes in Markdown.",
  "type": "article",
  "cover": "assets/covers/20261204T120000Z-3f9a2c.jpg",
  "favicon": "assets/favicons/9f2c41d0a7b3e8c1.png",
  "highlights": [
    {
      "id": "h_a1b2c3d4",
      "text": "The highlighted sentence.",
      "note": "Why it interests me.",
      "color": "yellow",
      "createdAt": "2026-12-05T09:20:00Z",
      "position": { "start": 120, "end": 138 }
    }
  ],
  "trashedAt": null,
  "broken": false,
  "reminder": null,
  "excerpt": "First lines of the extracted text…",
  "wordCount": 1240,
  "readingMinutes": 6,
  "lang": "en",
  "contentFile": "content.md",
  "originalHtmlFile": null,
  "contentHash": "f4317763…",
  "syncExcluded": false
}
```

### Required fields

| Field           | Type            | Description                                        |
| --------------- | --------------- | -------------------------------------------------- |
| `schemaVersion` | integer          | Version of this document (`1`; see below).     |
| `id`            | string          | Identifier and folder name. Immutable.    |
| `url`           | string          | Original URL. Never normalized or shortened.         |
| `savedAt`       | RFC 3339 string | Save date in UTC.                           |
| `updatedAt`     | RFC 3339 string | Last metadata modification, in UTC.       |

### Raindrop fields (new in v2)

All are optional: a v1 library reads without them and a v2 library stays readable by a
reader that only understands v1 because unknown fields are preserved.

| Field          | Type            | Default     | Description                                                                 |
| -------------- | --------------- | ----------- | --------------------------------------------------------------------------- |
| `collectionId` | string \| null  | `null`      | Collection; `null` = Unsorted. One collection per bookmark, like Raindrop. |
| `description`  | string          | `""`        | User-written description, up to 10,000 characters.                |
| `type`         | enum            | `"link"`    | `link`, `article`, `image`, `video`, `document` or `audio`.                  |
| `cover`        | string \| null  | `null`      | Relative path `assets/covers/<id>.jpg`.                                     |
| `favicon`      | string \| null  | `null`      | Relative path `assets/favicons/<hash>.png`.                                 |
| `highlights`   | array           | `[]`        | Embedded highlights (see below).                                           |
| `trashedAt`    | string \| null  | `null`      | Date it was moved to the trash; `null` = active.                       |
| `broken`       | boolean        | `false`     | The last check marked the link as dead.                               |
| `reminder`     | string \| null  | `null`      | RFC 3339. Reserved; kept even though 1.0 does not use it.                      |

**`description` is not `excerpt`.** `description` is user text and shown in the list;
`excerpt` is the automatic extract of `content.md` (at most 240 characters) and is rebuilt when
saving content. When importing Raindrop JSON, its `excerpt` field is stored in
`description`; when exporting, the reverse happens. So no import ever overwrites the automatic
extract.

`type` is inferred from the URL and content (`og:type`, extension, `Content-Type`), and the user
can correct it. An unknown value on import normalizes to `link`; the original value stays
in the export if preserved as an extra field.

### v1 fields that are kept

| Field              | Type            | Default    | Description                                                    |
| ------------------ | --------------- | -------------- | -------------------------------------------------------------- |
| `title`            | string          | `""`           | If empty, the URL is shown.                              |
| `author`           | string \| null  | `null`         | Detected author.                                               |
| `siteName`         | string \| null  | `null`         | Site name (`og:site_name` or the domain).                |
| `publishedAt`      | string \| null  | `null`         | Publication; RFC 3339 preferred, `YYYY-MM-DD` accepted.       |
| `status`           | `unread` \| `read` \| `archived` | `unread` | Reading status.                            |
| `favorite`         | boolean        | `false`        | Marked as favorite.                                         |
| `tags`             | array of string | `[]`            | Normalized tags.                                        |
| `folder`           | string \| null  | `null`         | **Legacy.** v1 folder path; read-only from v2.        |
| `notes`            | string          | `""`           | Free-form user notes. Admits Markdown.                     |
| `excerpt`          | string \| null  | `null`         | Automatic extract; derived, not editable.                    |
| `wordCount`        | integer \| null  | `null`         | Words in the plain text. Derived.                            |
| `readingMinutes`   | integer \| null  | `null`         | Estimate at 220 words/minute. Derived.                    |
| `lang`             | string \| null  | `null`         | Language declared by the page.                                |
| `contentFile`      | string          | `"content.md"` | Readable file inside the folder.                          |
| `originalHtmlFile` | string \| null  | `null`         | `original.html` if the HTML was saved.                          |
| `contentHash`      | string \| null  | `null`         | SHA-256 of `content.md`, to detect rewrites.           |
| `syncExcluded`     | boolean        | `false`        | Excluded from Git sync.                             |

`folder` is kept so no information is lost and a v1 export stays complete, but v2 neither
writes it nor uses it to organize: the source of truth is `collectionId`. It is not deleted during
migration.

Unknown fields are **preserved** when the file is rewritten (stored and returned as-is), so a future
version loses no data when an old version opens the library.

### Normalization rules

- Tags are stored lowercase, without `#`, without leading or trailing spaces, with internal
  spaces collapsed, no duplicates, at most 40 characters and 50 tags.
- `updatedAt` changes with any metadata modification, not with a simple read.
- `id` and `url` never change automatically.
- Saving is idempotent: saving the same URL again updates the existing article instead
  of duplicating it (URLs are compared ignoring `www.`, the trailing slash and the fragment).
- `trashedAt` does not change `collectionId`: on restore it returns to the original collection; if that
  no longer exists, to Unsorted.
- A bookmark in the trash does not appear in the normal list or search (`is:trash`
  includes it); its assets are kept until the trash is emptied.

## Highlights

They are stored **embedded** in `article.json` so a bookmark with its highlights is a single
portable document, with no orphaned files. The global highlights page is built in the
index.

| Field       | Type           | Required | Description                                                     |
| ----------- | -------------- | -------- | --------------------------------------------------------------- |
| `id`        | string         | yes          | `h_` + 8 hex; unique within the bookmark.                        |
| `text`      | string         | yes          | Highlighted text, 1–10,000 characters.                           |
| `note`      | string         | no          | User note, up to 10,000 characters; `""` by default.    |
| `color`     | string         | no          | `yellow` (default), `red`, `orange`, `green`, `teal`, `blue`, `indigo`, `purple`, `pink`, `brown`, `gray` or `cyan`. |
| `createdAt` | RFC 3339 string | yes         | Creation.                                                       |
| `updatedAt` | RFC 3339 string | no         | Last edit of text or note.                                 |
| `position`  | object \| null  | no          | `{ "start": 120, "end": 138 }`: character offsets in `content.md` when created. It is a hint; if it does not match, the highlight stays valid by its text. |

Ids are unique within a bookmark; the global API locates the bookmark by walking the
index. Deleting a bookmark deletes its highlights.

## `content.md`

Readable Markdown text. In a normal bookmark it is **empty**: the page content lives
in the browser, not in the library. It is filled when:

- the user enables `network.fetchContent` and the app downloads the article, or
- the extension sends the page HTML and the text is extracted, or
- the user archives the page (`original.html` + text).

The `excerpt`, `wordCount` and `readingMinutes` fields are derived from this file and are `null`
when it is empty.

Supported content (CommonMark subset):

- headings `#` … `######`
- paragraphs, with lines separated by a blank line
- emphasis `**bold**`, `*italic*`, `~~strikethrough~~`, `` `code` ``
- links `[text](https://…)` and images `![alt](https://…)`
- lists `- ` and `1. `, nested by indentation
- blockquotes `> `
- fenced code blocks with optional language
- pipe tables `| a | b |`
- horizontal rules `---`

Any other Markdown is kept as text. Links and images are resolved to absolute URLs
on extraction, so the file does not depend on the original URL to stay readable.

The file always ends with a single newline. An empty file is valid.

## `original.html`

An untouched copy of the received HTML, to audit what was saved or reprocess the extraction in the
future. It is **optional** and off by default (`storage.keepOriginalHtml`): it takes up much
more room and is not needed for reading. When enabled, it is not synced unless the user enables
`sync.includeOriginalHtml`.

## Assets

Images are resolved locally, never with Raindrop's screenshot service.

| Path                              | Content                                                | Limit   |
| --------------------------------- | -------------------------------------------------------- | -------- |
| `assets/covers/<id>.jpg`          | Bookmark cover, 640 px wide, JPEG quality 82.  | 400 KB   |
| `assets/favicons/<host-hash>.png` | Domain favicon, 32×32, PNG. `host-hash` = SHA-256 of the host, first 16 hex. | 64 KB |

- Downloading is **opt-in per action** ("Generate cover" button, "Fetch favicon", or an explicit batch).
  Saving a link downloads nothing.
- Cover order: `og:image`, `twitter:image`, `<link rel="image_src">`. If there is none, a
  deterministic per-domain gradient is used; no image is invented.
- If download, format or size fail, the bookmark is saved with no cover and this is reported;
  saving is never blocked.
- Assets are excluded from Git by default (`sync.includeAssets=false`); with the option on they
  are synced. `.dewdrop/` is never synced.
- Emptying the trash deletes the assets of deleted bookmarks; favicons are shared
  per host and cleaned up when no bookmark uses them.
- Until F7, the asset name is a **stable slot** (`.jpg` for covers, `.png` for favicons) and
  the bytes keep their real format (PNG, JPEG or WebP), detected by *magic bytes*; readers
  decode by content, not extension. F7 re-encodes the cover to JPEG at 640 px and the
  favicon to PNG at 32×32.

## Index and local state

`.dewdrop/` holds disposable state:

- `sync-state.json`: last sync, last error, pending commits.
- `ui-state.json`: expanded/selected collection, scroll and window filters.
- `backups/`: pre-migration copies.
- `index.redb`: optional index cache once the library passes ~5,000 bookmarks.

The search index lives in memory and is built from the files when the app
opens. `index.redb` is only a rebuildable cache (key `id` + mtime); never the source of
truth. If anything goes wrong, delete it or rebuild it (Settings → Rebuild index).

## Migration v1 → v2

It runs automatically when opening a library with `library.json` `schemaVersion: 1` or without
`collections.json`. It is **additive and lossless**: it deletes neither `folder`, `content.md` nor
`original.html`.

1. **Backup** to `.dewdrop/backups/pre-v2-<UTC>.json` (a complete logical export with
   all metadata and highlights) and a check that the count matches.
2. **Collection tree**: each distinct `folder` path becomes nested collections by
   its segments, reusing the existing collection with the same title and parent. No synonyms
   or the organizer are applied: migration keeps the structure as it is. `folder: null` or `""`
   leaves the bookmark in Unsorted.
3. **Assignment**: `collectionId` is written into each `article.json` (additive, atomic) and
   `folder` is kept.
4. **Writing the tree**: `collections.json` is written atomically; `library.json` is
   updated to `schemaVersion: 2` **last**.
5. **Report**: "N bookmarks migrated to M collections" with a link to the backup.

If the process is interrupted, migration is idempotent: on retry, already-written
`collectionId`s are respected, existing collections are reused and `library.json` stays at 1 until
the last step. If the backup fails, nothing is migrated.

### Restoring a v1 library

The app offers no automatic downgrade. To go back to 0.3.x: close the app, restore the
library from `.dewdrop/backups/pre-v2-<UTC>.json` by importing it in the app (Settings → Data →
Import JSON), or keep a full copy of the folder before migrating. `folder` is still in the
files, so a prior copy opens unchanged in the old version.

## Compatibility and evolution

- `library.json` `schemaVersion` is the version of the **set** (layout, collections, assets).
  `article.json` stays at `schemaVersion: 1` because all new fields are optional and
  additive; a v1 reader preserves them as unknown fields.
- A `library.json` with a version **higher** than supported makes opening fail with a
  clear error (`unsupported`) instead of losing data. That is why a library migrated to v2 does not
  open with 0.3.x.
- Future changes will be additive: new optional fields, never reusing a name with
  a different meaning.
- `/v1/articles` stays as an alias of `/v1/bookmarks` throughout 1.x; v1 clients keep
  working against a v2 library.

## Verification

The `dewdrop-core` tests cover the round trip of all these documents, atomic
writes, preservation of unknown fields, tag normalization, the collection
tree (cycles, order, deletion), highlights, v1 → v2 migration and index
rebuilds. Fixtures live in [`shared/fixtures/`](https://github.com/jackby03/dewdrop/blob/main/shared/fixtures):

- [`article-basico.html`](https://github.com/jackby03/dewdrop/blob/main/shared/fixtures/article-basico.html) — a page with a header,
  navigation, sidebar, comments and footer that must be discarded.
- [`article-largo.html`](https://github.com/jackby03/dewdrop/blob/main/shared/fixtures/article-largo.html) and
  [`article-notas.html`](https://github.com/jackby03/dewdrop/blob/main/shared/fixtures/article-notas.html) — a long article with lists,
  quotes and code, and a technical article.
- [`bundle-ejemplo.json`](https://github.com/jackby03/dewdrop/blob/main/shared/fixtures/bundle-ejemplo.json) — a real JSON export of an
  article, valid against [`export.schema.json`](https://github.com/jackby03/dewdrop/blob/main/shared/schemas/export.schema.json).
- `raindrop-export.{html,csv,json}` and `biblioteca-v1/` — real Raindrop import and migration.

The equivalent TypeScript types (for scripts and API clients) live in
[`shared/types/dewdrop.d.ts`](https://github.com/jackby03/dewdrop/blob/main/shared/types/dewdrop.d.ts).
