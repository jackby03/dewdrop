---
hide:
  - navigation
---

<div class="dew-hero" markdown="1">

# Your bookmark library, in your files

Dewdrop is a local copy of Raindrop.io, written in Rust: it stores links in
nested collections with tags, notes, descriptions and highlights, and lets you
search that whole archive instantly. No accounts. No cloud. No telemetry.
The library is a folder of documents you can copy, version with
Git or open twenty years from now, with this program or without it.

<div class="dew-actions">
  <a href="#quick-start" class="md-button md-button--primary">Get started</a>
  <a href="architecture/" class="md-button">See the architecture</a>
</div>

</div>

## What's included

<div class="dew-grid" markdown="1">

<div class="dew-card" markdown="1">

<span class="dew-card__icon" aria-hidden="true">:material-folder-outline:</span>

### [Nested collections](architecture.md)

Organize bookmarks in a tree with icons, colors and their own order.
"Unsorted" and the trash are system views, not folders you can delete
by accident.

</div>

<div class="dew-card" markdown="1">

<span class="dew-card__icon" aria-hidden="true">:material-format-quote-open-outline:</span>

### [Highlights](data-format.md#highlights)

Save highlighted quotes in twelve colors with notes, and browse them on a
global highlights page. They live inside each bookmark: nothing is left orphaned.

</div>

<div class="dew-card" markdown="1">

<span class="dew-card__icon" aria-hidden="true">:material-magnify:</span>

### [Syntax search](api.md)

Free text, `"exact phrase"`, `#tag`, `-exclude`, `collection:`,
`domain:`, `type:`, dates, `is:favorite` and `has:highlight`, backed by a
persistent `redb` index that rebuilds itself.

</div>

<div class="dew-card" markdown="1">

<span class="dew-card__icon" aria-hidden="true">:material-swap-horizontal:</span>

### [Import and export](data-format.md)

Raindrop (HTML, CSV, JSON and TXT), Chrome, Edge, Brave and Firefox profiles, and
standard bookmark HTML. Import is idempotent by normalized URL:
repeating it duplicates nothing.

</div>

<div class="dew-card" markdown="1">

<span class="dew-card__icon" aria-hidden="true">:material-puzzle-outline:</span>

### [Browser extension](extension.md)

Save the current page with a collection, tags and a note, or highlight the selection
straight from Chrome, Edge, Brave or Firefox. It only talks to `127.0.0.1`.

</div>

<div class="dew-card" markdown="1">

<span class="dew-card__icon" aria-hidden="true">:material-shield-check-outline:</span>

### [Privacy and sync](privacy.md)

Data leaves your machine only when you ask it to: full export from
Settings → Data and optional sync with your own Git repository.

</div>

</div>

## Quick start

### Desktop app

```powershell
cargo run -p dewdrop-app --release
```

When opening an empty library, Dewdrop shows a welcome modal to import
from Raindrop or your browser, create your first collection or
bookmark, or load sample data. The app itself serves the local API the
extension uses; no separate process is needed.

### Browser extension

```powershell
cd extension
pnpm install
pnpm build
```

Then load `extension/dist` as an unpacked extension in
`chrome://extensions` (or `edge://extensions`) with developer mode
on. The full guide, with permissions and a manual checklist, is in
[Installing the extension in development mode](extension-dev-mode.md). For
Firefox use `pnpm build:firefox` and `about:debugging`.

## What a library looks like

Files are the truth; everything else is derived and rebuildable:

```text
MyLibrary/
  library.json            format version (2)
  collections.json        collection tree
  articles/<id>/
    article.json          metadata, description, highlights, trash
    content.md            extracted text (optional)
    original.html         copy of the page (optional)
  assets/
    covers/  favicons/    covers and favicons downloaded on request
  .dewdrop/               redb index, backups and UI state
```

The full format —schemas, v1 → v2 migration and legacy fields— is in
[Library format](data-format.md).

## Keep reading

- [Architecture](architecture.md): why files and not a database,
  why a local HTTP API, and how a save flows.
- [Local API](api.md): v1/v2 endpoints, token, origin guards and examples.
- [Compatibility](compatibility.md): what has actually been tested, and on which
  browsers and systems.
- [Development](development.md): requirements, quality gates and how to
  contribute to the project and this documentation.

Dewdrop is free software under the
[AGPL-3.0-or-later](https://github.com/jackby03/dewdrop/blob/main/LICENSE) license.
