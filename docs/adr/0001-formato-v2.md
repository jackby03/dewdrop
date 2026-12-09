# ADR 0001: file-based v2 format and collections as entities

- **Status:** accepted
- **Date:** 5 December 2026
- **Deciders:** Tech Lead, with the scope approved by the user ("full development")
- **Scope:** `dewdrop-core`, `shared/schemas` formats, migration and documentation

## Context

Dewdrop 0.3.2 stores bookmarks as files with a flat `folder`. The project goal is a
local, open-source copy of Raindrop.io: nested collections with order, icon and
view; Unsorted and Trash; description, type, cover and favicon; highlights; syntax search;
Raindrop import/export and an extension with a collection picker.

The model must be fixed before writing code so Core, API, UI and extension work against
the same contract. The plan's open decisions were: `description` versus `excerpt`,
lossless migration, canonical path, asset syncing and storage.

## Decisions

### 1. Files remain the only source of truth

There is no proprietary database. `library.json` and `collections.json` are documents; each
bookmark is a folder with `article.json` and `content.md`. The search index is derived.

**Consequence:** exporting is copying the folder; the index is rebuilt; an optional `redb` cache
(pure Rust) can speed up starts of more than ~5,000 bookmarks, but is never
authoritative.

### 2. Collections are an entity, in a single `collections.json`

The full tree (id, parent, order, icon, color, view, dates) lives in one small file.
Reordering or moving is one atomic write, not an operation over N files. UI
state (expanded, selected, scroll) stays outside, in `.dewdrop/ui-state.json`, so it generates
neither noise nor Git conflicts.

**Rejected alternatives:**

- One folder per collection with metadata inside: moving a subtree means touching many paths and
  leaves orphans if it fails halfway.
- Keeping the tree in `library.json`: mixes stable metadata with data that changes daily and
  complicates migration.
- Collections derived from `folder`: allows no order, icons, views or empty collections.

**Accepted cost:** `collections.json` can produce Git conflicts. Mitigated with one small
file, stable ids, atomic writes and manual resolution; it is never auto-merged.

### 3. One collection per bookmark, `collectionId: null` = Unsorted

It is Raindrop's model and avoids ambiguity when moving, deleting and syncing. Tags remain
the cross-cutting dimension; no multiple collections are added.

### 4. `description` is a new field; `excerpt` stays derived

In v1, `excerpt` is the automatic extract of `content.md` (240 characters) and is recomputed on
save. Reusing it for the user's description would have overwritten data and broken the derivation.

- `description`: user text, up to 10,000 characters, editable, shown in the list.
- `excerpt`: automatic extract, not editable, rebuilt.
- Raindrop import/export: its `excerpt` maps to `description` and vice versa.

### 5. Highlights embedded in `article.json`

A highlight belongs to a bookmark and exports with it. Storing it inside avoids orphaned
files and makes copying the folder enough. The global page and highlight search are
built in the index. Ids (`h_` + 8 hex) are unique within the bookmark; the global API
walks the index.

### 6. Additive, exact v1 → v2 migration, with a copy

`folder` paths become collections by their segments, **without** applying synonyms or the
organizer: migration preserves the structure, it does not reinterpret it. `folder` is not deleted; it is
kept as a read-only legacy field. Before touching anything, a full export is written to
`.dewdrop/backups/pre-v2-<UTC>.json`; if the copy fails, nothing is migrated. The process is idempotent
and `library.json` moves to `schemaVersion: 2` in the last step.

**Consequence:** a v2 library does not open with 0.3.x (the reader rejects higher versions). It is
deliberate: an old version does not understand `collectionId` and could disorder the library.
Going back means restoring the copy or a prior full copy.

### 7. `library.json` v2; `article.json` stays at v1

`article.json` only gains optional fields and preserves unknown ones, so its version
number does not change. The set version (layout, collections, assets) is marked by
`library.json: schemaVersion: 2`. This keeps the article format compatible and concentrates the
version barrier in one document.

### 8. Local assets, excluded from Git by default

Covers (`assets/covers/<id>.jpg`, 640 px, JPEG, ≤400 KB) and favicons
(`assets/favicons/<host-hash>.png`, 32×32, ≤64 KB). Downloaded only on explicit action; never
when saving a link. Excluded from Git unless `sync.includeAssets=true`; `original.html` follows the
same rule with `sync.includeOriginalHtml`. So the repository does not bloat and the essential data
(metadata, text) stays synced.

### 9. Unsorted and Trash are views, not collections

`collectionId: null` is Unsorted; non-`null` `trashedAt` is Trash. No system
collections are stored, they cannot be renamed or deleted and do not appear in `collections.json`. On
restore the original collection is kept; if it no longer exists, the bookmark goes to Unsorted.

### 10. Explicit collection deletion, with counts

Deleting a collection deletes its subtree and moves its bookmarks to Unsorted (by default) or to the
trash (`strategy=trash`). The UI shows how many bookmarks and subcollections are affected
before confirming. There is no silent recursive deletion.

## Consequences

- Core implements `collections.rs`, `highlights.rs`, `search/query.rs`, `assets.rs`, `migrate.rs`,
  `import/raindrop.rs` and `export/raindrop.rs`; `organize` now operates on collections.
- API adds `/v1/collections`, `/v1/highlights`, `/v1/trash` and `/v1/search`; `/v1/articles` stays
  as an alias.
- UI splits the window into sidebar, content, details and modals; the tree and drag & drop use
  `collections.json`, not `folder`.
- Extension gains a collection picker, tags, note and "highlight selection".
- QA adds round-trip fixtures, migration over a real v1 library and performance at
  10,000 bookmarks.
- The plan and this ADR are the reference if a discrepancy appears.

## Decisions still open (do not block F0)

- **Product name:** *Dewdrop* is kept with the subtitle "your local Raindrop" throughout
  1.0; a change to *Open Raindrop* is decided at F8 and affects neither format nor paths.
- **Reminders:** out of 1.0; the `reminder` field is accepted and preserved so no data is lost
  in future imports.
- **Masonry:** the view is admitted in the schema and implemented if F2/F7 need it; it does not block
  data parity.

## References

- [`docs/data-format.md`](../data-format.md) — normative specification.
- [`docs/plan-raindrop-local.md`](../plan-raindrop-local.md) — phases and acceptance criteria.
- [`docs/architecture.md`](../architecture.md) — components and flows.
- Schemas: [`shared/schemas/article.schema.json`](https://github.com/jackby03/dewdrop/blob/main/shared/schemas/article.schema.json) and
  [`shared/schemas/collections.schema.json`](https://github.com/jackby03/dewdrop/blob/main/shared/schemas/collections.schema.json).
