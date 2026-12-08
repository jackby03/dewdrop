# Dewdrop

**Local-first, open-source bookmark manager (AGPL-3.0)** inspired by [Raindrop.io](https://raindrop.io). Save your favorite links on disk with nested collections, highlights, tags, notes, and fast offline search. Import from Raindrop, Chrome, Edge, Brave, or Firefox and export anytime.

No accounts. No cloud lock-in. No telemetry. Your library is plain files you can back up, version with Git, or open twenty years from now.

> **Naming.** The product is **Dewdrop**. The codebase keeps the original
> `pocket`/`open-pocket` identifiers for backwards compatibility: crate names,
> the `pocket` CLI, the `.open-pocket/` metadata folder inside the library and
> the `OPEN_POCKET_*` environment variables. They are technical identifiers, not
> branding.

---

## Features

- **Save anywhere**: add links from the desktop app, CLI, or browser extension (Chrome, Edge, Brave, Firefox).
- **Nested collections**: organize bookmarks in a tree with custom colors, counters, `Unsorted`, and `Trash`.
- **Views & batch actions**: List, Simple, and Grid views; multi-select, batch tagging/moving, and drag & drop.
- **Highlights**: save highlighted quotes with 12 colors and notes, and browse them in a global Highlights view.
- **Instant search**: full-text and structured syntax (`"exact phrase"`, `#tag`, `-exclude`, `collection:`, `domain:`, `type:`, `created:`, `updated:`, `is:favorite`, `is:unsorted`, `is:trash`, `has:highlight`) backed by a persistent `redb` index.
- **Import & export**: Raindrop (HTML, CSV, JSON, TXT), Chrome/Edge/Brave profiles, and standard browser HTML bookmarks.
- **Full backups**: `pocket backup` and `pocket restore` for complete library snapshots (`library.json`, `collections.json`, `articles/`, `assets/`).
- **Local HTTP API & CLI**: `/v1/collections`, `/v1/bookmarks`, `/v1/highlights`, `/v1/search`, `/v1/trash`, plus `/v1/articles` compatibility alias.
- **Optional AI & rules**: organize by domain/rules (`pocket organize`) or opt-in AI suggestions.

---

## Quick Start

### Desktop App

```powershell
cargo run -p pocket-app --release
```

When opening an empty library, Dewdrop shows a welcome modal to import from Raindrop/browsers, create your first collection/bookmark, or load sample data.

### Local Server & CLI

```powershell
# Start the local API server for the browser extension
cargo run -p pocket-cli -- serve

# Useful CLI commands
cargo run -p pocket-cli -- collections
cargo run -p pocket-cli -- search "#rust is:favorite"
cargo run -p pocket-cli -- backup
cargo run -p pocket-cli -- restore <backup-path>
```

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

- `crates/pocket-core`: v2 data model, nested collections, highlights, search grammar, `redb` persistent index, Raindrop import/export, and full backup/restore.
- `crates/pocket-server`: local HTTP API v2 (with `/v1/articles` alias).
- `crates/pocket-cli`: CLI (`pocket`).
- `crates/pocket-app`: native desktop UI (`egui`).
- `extension/`: MV3 browser extension (TypeScript).

---

## License

Licensed under the [GNU Affero General Public License v3.0](LICENSE) (`AGPL-3.0-or-later`).
