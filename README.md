# Dewdrop

**Local-first, open-source bookmark manager (AGPL-3.0)** inspired by [Raindrop.io](https://raindrop.io). Save your favorite links on disk with nested collections, highlights, tags, notes, and fast offline search. Import from Raindrop, Chrome, Edge, Brave, or Firefox and export anytime.

No accounts. No cloud lock-in. No telemetry. Your library is plain files you can back up, version with Git, or open twenty years from now.

Full documentation (guides, local API, library format, architecture): **[jackby03.github.io/dewdrop](https://jackby03.github.io/dewdrop/)** — sources in [`docs/`](docs/), built with MkDocs + Material and deployed to GitHub Pages (`python scripts/build_docs.py serve` to preview locally).

> **Upgrading from Open Pocket?** Dewdrop picks up existing libraries and
> configuration automatically, still accepts the old `OPEN_POCKET_*`
> environment variables as a fallback, and migrates the local `.open-pocket/`
> state folder on first open.

---

## Features

- **Save anywhere**: add links from the desktop app or the browser extension (Chrome, Edge, Brave, Firefox).
- **Nested collections**: organize bookmarks in a tree with custom colors, counters, `Unsorted`, and `Trash`.
- **Views & batch actions**: List, Simple, and Grid views; multi-select, batch tagging/moving, and drag & drop.
- **Highlights**: save highlighted quotes with 12 colors and notes, and browse them in a global Highlights view.
- **Instant search**: full-text and structured syntax (`"exact phrase"`, `#tag`, `-exclude`, `collection:`, `domain:`, `type:`, `created:`, `updated:`, `is:favorite`, `is:unsorted`, `is:trash`, `has:highlight`) backed by a persistent `redb` index.
- **Import & export**: Raindrop (HTML, CSV, JSON, TXT), Chrome/Edge/Brave profiles, and standard browser HTML bookmarks.
- **Full backups**: complete library snapshots (`library.json`, `collections.json`, `articles/`, `assets/`) from Settings → Data.
- **Local HTTP API**: `/v1/collections`, `/v1/bookmarks`, `/v1/highlights`, `/v1/search`, `/v1/trash`, plus the `/v1/articles` compatibility alias.
- **Optional AI & rules**: organize by domain/rules from the Health page or opt-in AI suggestions.

---

## Quick Start

### Desktop App

```powershell
cargo run -p dewdrop-app --release
```

When opening an empty library, Dewdrop shows a welcome modal to import from Raindrop/browsers, create your first collection/bookmark, or load sample data.

The desktop app also runs the local HTTP API the browser extension talks to; no separate server process is needed.

### Browser Extension (MV3)

1. Build the extension:
   ```powershell
   cd extension
   pnpm install
   pnpm build
   ```
2. Open `chrome://extensions` (or `edge://extensions`), enable **Developer mode**, and click **Load unpacked** pointing to `extension/dist`.
3. For Firefox, run `pnpm build:firefox` and load `extension/dist/manifest.json` in `about:debugging#/runtime/this-firefox`.

---

## Architecture

- `crates/dewdrop-core`: v2 data model, nested collections, highlights, search grammar, `redb` persistent index, Raindrop import/export, and full backup/restore.
- `crates/dewdrop-server`: local HTTP API v2 (with `/v1/articles` alias).
- `crates/dewdrop-app`: native desktop UI (`egui`).
- `extension/`: MV3 browser extension (TypeScript).

---

## License

Licensed under the [GNU Affero General Public License v3.0](LICENSE) (`AGPL-3.0-or-later`).
