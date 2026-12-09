# Architecture

Dewdrop is a **local copy of Raindrop.io**: bookmarks with nested collections, tags,
description, highlights, covers and trash. It has no article reader; the site opens in the
system browser. Text extraction and page archiving exist, but are optional
and off by default.

## Principles

1. **Files are the truth.** The library is a folder of portable documents
   ([`data-format.md`](data-format.md)). Everything else —index, sync state, caches—
   is derived and rebuildable.
2. **No account, no server.** The app works with the network off and without signing up. The
   only network service is the extension's local API, which never leaves your machine.
3. **The user owns the data.** Exporting is copying a folder; leaving is not using the
   program. Nothing stays locked in a proprietary database.
4. **Least privilege.** The extension only acts when you click Save and only talks to
   `127.0.0.1`.

## Components

```text
┌──────────────────────────────┐        ┌────────────────────────────┐
│  Extension (WebExtensions)   │        │  Desktop UI                │
│  TypeScript · MV3            │        │  Rust + egui/eframe        │
│  popup · options · worker    │        │  library · collections     │
└──────────────┬───────────────┘        └─────────────┬──────────────┘
                │ HTTP loopback + Bearer                │ direct calls
                ▼                                       ▼
       ┌────────────────────────────────────────────────────────┐
       │  dewdrop-server · axum API (127.0.0.1, token, CORS)     │
       └───────────────────────────┬────────────────────────────┘
                                   │ Arc<Mutex<Service>>
                                   ▼
       ┌────────────────────────────────────────────────────────┐
       │  dewdrop-core                                           │
       │  model · library · extract · index · sync · import/export │
       └────────────────────────────────────────────────────────┘
```

| Crate           | Responsibility                                                                 |
| --------------- | ------------------------------------------------------------------------------- |
| `dewdrop-core`   | Model, library read/write, collections, highlights, extraction, index, Git, assets, migration, import/export. No UI and no outbound network except explicit downloads. |
| `dewdrop-server` | Local HTTP API: routing, token, CORS, server lifecycle.               |
| `dewdrop-app`    | Native window (eframe/egui), list/card views, details, settings, background jobs. |

The original spec spoke of `desktop/` and `shared/`. In this repository the desktop
is three crates (`crates/dewdrop-*`) because the code is shared between the window and the API;
`shared/` keeps what is not Rust (schemas and fixtures).

## The v2 model

The format is specified in [`data-format.md`](data-format.md) and frozen in
[ADR 0001](adr/0001-formato-v2.md). In short:

- **`collections.json`** holds the full tree (id, parent, order, icon, color, view). UI
  state (expanded, scroll) lives in `.dewdrop/ui-state.json`.
- **`article.json`** gains optional fields: `collectionId`, `description`, `type`, `cover`,
  `favicon`, `highlights`, `trashedAt`, `broken` and `reminder`. `article.json` stays at
  `schemaVersion: 1`; `library.json` moves to `2`, which is the version barrier.
- **Unsorted and Trash are views**, not collections: `collectionId: null` and `trashedAt`. So there are
  no system entities to delete or move.
- **`description` is not `excerpt`**: the former is written by the user; the latter is the automatic
  extract of `content.md` and is rebuilt.
- **Assets** (`assets/covers`, `assets/favicons`) are downloaded only on explicit action and are
  excluded from Git by default. The library stays portable without them.
- **Migration v1 → v2** is additive, with a copy in `.dewdrop/backups/`, `folder` paths turned
  into collections without reinterpreting them, and `folder` kept as a legacy field.
- **Index**: in memory at startup; optional `redb` cache (rebuildable) from ~5,000
  bookmarks up. It is never the source of truth.

## Why Rust + egui

| Option                          | Advantage                                                    | Reason to reject                                      |
| ------------------------------- | ---------------------------------------------------------- | ------------------------------------------------------------ |
| **Rust + eframe/egui** (chosen)| One binary, no web runtime, system typography, instant start. | The UI design is written by hand.                  |
| Tauri + web frontend            | Modern, reusable web UI.                              | Two toolchains and a web runtime for a reading app.     |
| Electron                        | Huge ecosystem.                                          | 100+ MB, Node and embedded Chromium to read text.          |
| Local server + browser      | Zero extra toolchain.                                   | Not a desktop application; tabs and browser permissions. |

The UI starts from the current visual language (neutral surface, one accent, rounded cards,
system typography) but adopts Raindrop's three-panel layout: collections sidebar,
list or cards, and details with description, collection, tags, highlights and notes.

## Why a local HTTP API and not *native messaging*

The spec left both options open. **HTTP on loopback** was chosen:

| Criterion                  | Local HTTP API                                        | Native messaging                                              |
| ------------------------- | ----------------------------------------------------- | ------------------------------------------------------------- |
| Installation               | Nothing: the app is already listening.                               | Native manifest per browser + registry keys on Windows + absolute path per system. |
| Extension ID        | Irrelevant.                                          | Must be fixed (public key) for the manifest to recognize it. |
| Multi-browser           | The same code for Chrome, Edge and Firefox.           | Different files and paths per browser and system.            |
| Debugging                | `curl`, the smoke test and the browser tools.                    | You have to debug a process's stdin/stdout.                    |
| Attack surface      | Local TCP port, mitigated with token + origin + loopback. | No port, but an executable installed on the system. |

Accepted risks and their mitigations:

- **Any local program can call the API.** It could also read the library files, so the security model does not change: the token stops a *web page* or a casual process, not software running with the user's permissions.
- **Web origins.** The API requires `Authorization` (not a simple request), checks that the `Origin`, if present, is an extension scheme and answers the *preflight* with
  `Access-Control-Allow-Private-Network: true` so Chrome does not block the loopback connection.
  A web page in the same browser cannot read or write.
- **The token is shown in the UI and stored in the configuration** (user permissions on Unix).
  It is never written to the library nor synced.

## One process, three faces

```text
main thread     ── eframe/egui: draws the window and handles keyboard/mouse
"api" thread    ── tokio runtime: axum listening on 127.0.0.1
worker threads ── download + extraction, sync, import/export
```

- GUI and API share an `Arc<Mutex<Service>>`: what the extension saves is written to the same files the window is showing.
- Every few seconds the window checks whether the library changed (fingerprint of `id + updatedAt`) and
  reloads the list: so an article saved from the browser appears without a restart.
- Slow operations (network, Git, disk) run on worker threads and report results over
  channels; the UI never blocks on a download.

## Save flow

```text
                 app: you paste a URL                  extension: Save button
                         │                                   │
                         │                                   ├─ runs readPage (title, selection)
                         │                                   └─ POST /v1/articles (token + Origin)
                         ▼                                   ▼
                  Service::save  ◀───────────────────────────┘
                         ├─ normalizes the URL
                         ├─ if `network.fetchContent` is on, downloads and extracts (optional)
                         ├─ writes article.json + content.md (atomic)
                         └─ updates the in-memory index
                         │
                         ▼
              201 Created { id, title, alreadyExisted, … }
```

Saving a bookmark **does not download the page** by default: it is instant and works offline.
If the user enables content download, the app reuses the same extractor that serves link
imports.

## Importing from browsers

`dewdrop-core::browser_bookmarks` reads each Chrome, Edge, Brave,
Chromium, Vivaldi or Opera profile's `Bookmarks` file:

- Chrome stores it at `%LOCALAPPDATA%\<browser>\User Data\<profile>\Bookmarks` (macOS and Linux
  have equivalent paths).
- The document is JSON with a tree of folders and `{type: "url", name, url, date_added}` entries.
- **Folders become tags** (at most three levels, ignoring "Bookmarks bar" and similar).
- `date_added` is microseconds since 1601; it converts to RFC 3339.
- Duplicates are detected by URL (no `www.`, no trailing slash, no fragment).

Firefox uses SQLite (`places.sqlite`), so its route is exporting to HTML and importing it.

## Raindrop import and export

`raindrop/mod.rs` reads the export HTML, the CSV and the Raindrop API JSON. It keeps the
collection tree, the description (Raindrop's `excerpt` maps to `description`), notes,
tags, favorite, dates, cover and highlights when present. It previews counts before
writing and imports idempotently by normalized URL.

Export back offers HTML, CSV and JSON under the same rules; the round trip is tested with
real fixtures. Browsers keep importing the HTML through their usual menu.

## Search and index

The index is an in-memory cache: a list of documents with flattened fields and their plain
text. With 10,000 bookmarks, rebuilding it at every start misses the budget
([ADR 0002](adr/0002-indice-persistente.md)): it is persisted in `.dewdrop/index.redb`, loaded
first so the window responds, then reconciled in the background by `(mtime, size)`
reading only what changed. The cache is rebuildable and never the source of truth.

- Free query: every term must appear (AND), case- and accent-sensitive as written.
- v2 syntax (`search/query.rs`): `#tag`, `"exact phrase"`, `collection:`, `domain:`,
  `type:`, `created:>=YYYY-MM-DD`, `updated:`, `is:favorite|unsorted|trash`,
  `has:highlight`, `highlight:"text"` and `-word` to exclude.
- Ranking: title 6, tags 4, description and notes 3, URL 2, highlight 2, body 1; ties broken
  by date.
- Filters: tag, collection (including its subtree), status, favorites, archived and trash.
- Target: under 100 ms with 10,000 bookmarks and a 150 ms debounce.
- Rebuildable: Settings → Rebuild index, or delete `.dewdrop/`.

**Decision: no SQLite.** The MVP builds with no C dependencies (see below), and at this scale
—personal libraries of thousands of articles— an in-memory index with `contains` is simpler,
cannot corrupt and needs no migrations. The interface (`SearchIndex`) is isolated so FTS5 can be
added later without touching the data format.

## Compilation without native dependencies

The original development environment could not build C (the MSVC compiler failed when invoked
from `cc-rs`), so the whole tree stays **C-free**:

- HTTP with `reqwest` + `native-tls` (Schannel on Windows, Security.framework on macOS, system OpenSSL on Linux) instead of `rustls`/`aws-lc-sys`.
- SQLite replaced by the in-memory index described above.
- `scraper`/`html5ever` and `egui` are pure Rust.

Practical consequence: on Linux you need OpenSSL installed (standard) and you need no `cmake`,
`nasm` or C compiler beyond Rust linking.

## Consistency and errors

- Atomic writes: temp file in the same directory + `rename`; `article.json` last.
- `collections.json` is written whole and atomically: moving or reordering is a single write.
- The v1 → v2 migration takes a prior copy, is idempotent and updates `library.json` last.
- Errors are modeled in an enum with a stable `code()` (`invalid_url`, `not_found`,
  `sync_conflict`, `git_unavailable`, `collection_not_found`, `collection_cycle`,
  `highlight_not_found`…), which the API translates to HTTP codes and the app to messages.
- Sync never forces: on conflicts it runs `merge --abort` and returns the conflicting files,
  leaving the local copy intact.

## Rejected alternatives

- **Database as source of truth**: contradicts the portable-data goal.
- **Own sync server**: creates accounts and infrastructure dependence, exactly what the spec excludes.
- **Store-published extension**: the MVP installs in development mode (see
  [`extension-dev-mode.md`](extension-dev-mode.md)).
