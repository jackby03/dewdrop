# Local API

The desktop app exposes an HTTP API on **loopback only** so the extension (and
any script) can save articles. There is no remote API: this is the only network endpoint
Dewdrop serves.

- Base: `http://127.0.0.1:47821` by default (port configurable in Settings → Local API).
- Authentication: `Authorization: Bearer <token>` on **every** route. The token is generated at
  first start and shown in Settings → Local API.
- Maximum body: 16 MiB (the HTML of a large page fits easily).
- Format: JSON in UTF-8; errors always have the same shape.

## Startup

The API comes up with the desktop app:

```powershell
cargo run -p dewdrop-app
```

Port, host and token are configured in **Settings → Local API**. The API listens on
loopback only and every route requires the token.

## Routes

| Method   | Route                | Description                                                  |
| -------- | ------------------- | ------------------------------------------------------------ |
| `GET`    | `/`                 | API index (name, version, routes).                    |
| `GET`    | `/v1/health`        | Status, version, article count and library path. |
| `GET`    | `/v1/articles`      | List/search bookmarks. Parameters: `q`, `tag`, `folder`, `domain`, `unfiled`, `status`, `favorite`, `includeArchived`, `limit`. |
| `GET`    | `/v1/folders`       | Folders with their bookmark counts (subtrees included).     |
| `POST`   | `/v1/articles`      | Saves a bookmark (by default without downloading the page).     |
| `GET`    | `/v1/articles/{id}` | Article metadata + Markdown.                            |
| `PATCH`  | `/v1/articles/{id}` | Changes title, status, favorite, tags, folder, notes or sync exclusion. |
| `DELETE` | `/v1/articles/{id}` | Deletes the article from the library.                           |
| `GET`    | `/v1/tags`          | Tags in use with their counts.                             |
| `GET`    | `/v1/sync`          | Git status (never touches the network).                            |
| `POST`   | `/v1/sync`          | Runs a sync (may take a while).                    |
| `POST`   | `/v1/index`         | Rebuilds the index from the files.                     |

### v2 routes (local Raindrop)

| Method | Route | Description |
| --- | --- | --- |
| `GET` | `/v1/collections` | Flat collection tree with `parentId`, `path` and counts, plus Unsorted and Trash. |
| `POST` | `/v1/collections` | Creates a collection (`title`, `parentId?`, `icon?`, `color?`, `view?`). |
| `PATCH` | `/v1/collections/{id}` | Renames, moves (`parentId`), reorders (`sort`), or changes icon, color and view. |
| `DELETE` | `/v1/collections/{id}?strategy=unsorted\|trash` | Deletes the collection and its descendants; bookmarks go to Unsorted (default) or to the trash. |
| `GET` | `/v1/collections/{id}/bookmarks` | Bookmarks in the collection, with `includeChildren`, `limit` and `offset`; includes subcollections. |
| `GET` | `/v1/bookmarks` | Lists and searches. Parameters: `q`, `collectionId`, `tag`, `domain`, `type`, `status`, `favorite`, `trash`, `includeArchived`, `limit`, `offset`. |
| `POST` | `/v1/bookmarks` | Saves a bookmark; accepts `collectionId`, `description` and `type` on top of the v1 fields. |
| `GET` | `/v1/bookmarks/{id}` | Metadata + Markdown + highlights. |
| `PATCH` | `/v1/bookmarks/{id}` | Edits title, description, note, tags, collection (`collectionId: null` = Unsorted), type, favorite, status, sync exclusion or `trashed`. |
| `DELETE` | `/v1/bookmarks/{id}` | Moves to the trash. With `?permanent=true` it really deletes. |
| `GET` / `POST` | `/v1/bookmarks/{id}/highlights` | Lists or creates the bookmark's highlights. |
| `GET` | `/v1/highlights` | Global page; filters `q`, `articleId`, `collectionId`, `limit`, `offset`. |
| `PATCH` / `DELETE` | `/v1/highlights/{id}` | Edits or deletes a highlight by its global id. |
| `GET` | `/v1/trash` | Bookmarks in the trash. |
| `POST` | `/v1/trash/empty` | Empties the trash and its covers; returns `{ "removed": n }`. |
| `POST` | `/v1/trash/{id}/restore` | Restores a bookmark to its original collection (or Unsorted if it no longer exists). |
| `GET` | `/v1/search?q=` | Search with the Raindrop grammar (`#tag`, `collection:`, `is:trash`…); optional `includeArchived`. |

`/v1/articles` remains the v1 alias of `/v1/bookmarks` for reading, saving and editing. Its
`DELETE` keeps the old behaviour (**permanent deletion**); soft delete lives in
`DELETE /v1/bookmarks/{id}`.

### Collections

```http
POST /v1/collections
Authorization: Bearer <token>
Content-Type: application/json

{ "title": "Security", "parentId": null, "icon": "shield", "color": "#e5484d", "view": "grid" }
```

```json
{
  "id": "c_7f3a2b91",
  "title": "Security",
  "parentId": null,
  "sort": 0,
  "icon": "shield",
  "color": "#e5484d",
  "view": "grid",
  "path": "Security",
  "directCount": 12,
  "totalCount": 37,
  "createdAt": "2026-12-05T04:00:00Z",
  "updatedAt": "2026-12-05T04:00:00Z"
}
```

`GET /v1/collections` returns `{ "collections": [...], "unsorted": {"id":"-1","count":n}, "trash": {"id":"-99","count":n}, "count": n }`.
The list is flat: the client builds the tree from `parentId` and `sort`. `GET /v1/collections/{id}/bookmarks`
adds `children` with the direct subcollections. `DELETE` never deletes bookmarks: it moves them.

### Highlights

```http
POST /v1/bookmarks/{id}/highlights
{ "text": "…", "note": "…", "color": "blue", "position": { "start": 120, "end": 180 } }
```

`color` accepts `yellow`, `red`, `green`, `blue`, `purple`, `pink` and `orange`; an unknown value
falls back to `yellow` so the highlight is never lost. `position` is optional. In `PATCH`, `"position": null`
removes the selector and omitting it leaves it unchanged.

### Trash

- A bookmark with `trashedAt` does not appear in normal lists or searches; `?trash=true` or
  `is:trash` show it.
- Restoring keeps `collectionId`; if the collection no longer exists, it falls back to Unsorted.
- Emptying the trash deletes the bookmark's folder, its cover and its index entry.

### v2 search

```text
free text           "exact phrase"     #tag      -exclude
collection:Security   domain:github.com   type:video
created:>=2026-01-01  created:<2025-01-01  updated:>2026-06-01
is:favorite   is:unsorted   is:trash   has:highlight   highlight:"text"
```

`GET /v1/search?q=` returns the same object as `/v1/bookmarks` (`items`, `count`, `total`,
`offset`, `limit`, `query`). Results include `collectionId`, `type`, `trashed`,
`highlightCount`, `cover` and `favicon`.


### What the extension uses (0.4)

- `GET /v1/collections` and `GET /v1/tags` when the popup opens.
- `GET /v1/bookmarks?q=<url>` to detect whether the bookmark already exists (comparing the
  normalized URL).
- `PATCH /v1/bookmarks/{id}` to update the title, tags, note or collection of an existing bookmark
  **without rewriting `content.md`**.
- `POST /v1/bookmarks` only for new bookmarks, with `collectionId`, `notes`, `tags`, `title` and,
  optionally, `html`. The extension does not send `selection` when saving: that text goes only to the
  highlight, so content is never replaced.
- `POST /v1/bookmarks/{id}/highlights` with `text` and `color`; the popup omits `position` because DOM
  offsets do not match `content.md` offsets.
- `GET /v1/bookmarks/{id}` only to avoid duplicating an identical highlight.
- If `/v1/bookmarks` answers `404 not_found` (v1 app), the extension retries `POST /v1/articles`
  without a collection.

## Saving an article

```http
POST /v1/articles
Authorization: Bearer <token>
Content-Type: application/json

{
  "url": "https://example.com/article",
  "title": "Tab title",      // optional
  "tags": ["reading", "design"],        // optional
  "folder": "Design/References",       // optional
  "html": "<!doctype html>…",           // optional: skips the download
  "selection": "selected text",    // optional: used if there is no extraction
  "notes": "",                          // optional
  "favorite": false                     // optional
}
```

`201 Created` response:

```json
{
  "id": "20261204T120000Z-3f9a2c",
  "title": "How to read better on screen",
  "url": "https://example.com/article",
  "status": "unread",
  "tags": ["reading", "design"],
  "wordCount": 268,
  "readingMinutes": 2,
  "savedAt": "2026-12-04T12:00:00Z",
  "alreadyExisted": false,
  "extractionFailed": false,
  "message": "Article saved"
}
```

Notes:

- Saving a bookmark **does not download the page**: the app writes the link and returns the
  result instantly. If the user enables `network.fetchContent` (Settings), or `html` is sent,
  the app also extracts the article text and fills in the reading fields.
- If the download or extraction fails, the link is saved anyway with
  `extractionFailed: true` and the reason in `message`.
- Saving the same URL twice updates the existing article (`alreadyExisted: true`) instead
  of duplicating it.

## Searching

```http
GET /v1/articles?q=plain%20files&tag=rust&status=read&limit=20
Authorization: Bearer <token>
```

```json
{
  "items": [
    {
      "id": "20261204T120000Z-3f9a2c",
      "title": "Notes on Rust and plain files",
      "url": "https://example.com/rust",
      "snippet": "…plain files force you to decide…",
      "savedAt": "2026-12-04T12:00:00Z",
      "status": "read",
      "tags": ["rust", "data"],
      "favorite": true,
      "wordCount": 145,
      "readingMinutes": 1,
      "score": 42
    }
  ],
  "count": 1,
  "query": "plain files"
}
```

## Errors

```json
{ "error": { "code": "invalid_url", "message": "Invalid URL: «javascript:alert(1)» (only http and https are allowed)" } }
```

| HTTP | `code`                                        | When                                          |
| ---- | --------------------------------------------- | ----------------------------------------------- |
| 400  | `invalid_url`, `invalid_argument`, `invalid_id`, `not_a_library` | Incorrect input data. |
| 401  | `unauthorized`                                | Token missing or does not match.                   |
| 403  | `origin_not_allowed`                          | An `Origin` that is not an extension.               |
| 404  | `not_found`, `collection_not_found`, `highlight_not_found` | The resource does not exist.              |
| 409  | `sync_conflict`, `collection_cycle`           | Git conflict, or a collection that would move inside itself. |
| 422  | `unsupported`                                 | Operation not supported by this version.        |
| 502  | `network`, `extract_failed`                   | The download or extraction failed.              |
| 503  | `git_unavailable`                             | Git is not installed or cannot run.   |
| 500  | `io`, `invalid_json`, `git_failed`, `config`  | Unexpected errors (logged).   |

## CORS and private network

- Only origins with an extension scheme are accepted (`chrome-extension://`, `moz-extension://`,
  `safari-web-extension://`, `ms-browser-extension://`). A web `Origin` gets `403`.
- `OPTIONS` answers `204` with the `Access-Control-Allow-Origin` reflected, methods, headers,
  `Access-Control-Max-Age` and `Access-Control-Allow-Private-Network: true` (needed so
  Chrome lets an extension call loopback).
- Requests without an `Origin` (curl, PowerShell) are accepted if they carry the token.

## Examples

```bash
# PowerShell
$token = (Get-Content "$env:APPDATA\dewdrop\config.json" | ConvertFrom-Json).api.token
Invoke-RestMethod http://127.0.0.1:47821/v1/health -Headers @{ Authorization = "Bearer $token" }
```

```bash
# curl
curl -s http://127.0.0.1:47821/v1/articles \
  -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"url":"https://example.com/article","tags":["reading"]}'
```

The test [`crates/dewdrop-server/tests/http_smoke.rs`](https://github.com/jackby03/dewdrop/blob/main/crates/dewdrop-server/tests/http_smoke.rs)
runs the full sequence (health, 401, CORS preflight, disallowed origin, save with HTML,
search, collections, highlights and trash) against a real server on an ephemeral port.

## Versioning

Routes carry the `/v1/` prefix. Breaking changes will open `/v2/`; new fields are
added without breaking old clients.
