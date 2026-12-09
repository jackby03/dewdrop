# ADR 0002: persistent index for startup and search at 10,000 bookmarks

- **Status:** accepted
- **Date:** 5 December 2026
- **Deciders:** Tech Lead, from QA's measurement
- **Scope:** `dewdrop-core` (index), F7 performance budget

## Context

QA measured startup with 10,000 bookmarks: **7.39 s** against a budget of **1.5 s**. The
breakdown is a 2.8 s metadata scan and a 5.3 s full read of `content.md` files. Search barely
meets budget (p95 82 ms, worst case 110 ms), but the margin is minimal.

The current index is an in-memory cache rebuilt at startup. `fingerprint()` walks
every `article.json` and then `read_all()` walks them again and reads all content: the
work doubles and no start is spared the full read. At 275 bookmarks it is
imperceptible; at 10,000 it misses the F7 goal.

## Decision

Add a **persistent index in `.dewdrop/index.redb`** (redb is pure Rust, no C), always treated
as a derived cache:

1. **Hot load first.** When opening the library, the `index.redb` snapshot loads and the
   UI can list and search right away. No scan is awaited to show the window.
2. **Background reconciliation.** A single pass over `articles/*/article.json` compares
   `(mtime, size)` against what is stored; it only reads `content.md` of new or changed articles and
   removes from the index ids that no longer exist. No second scan, no mass read.
3. **Cold build without blocking.** If there is no cache, a different version or corruption, it
   rebuilds with progress and search returns what has been indexed so far; the window never freezes.
4. **Key and content.** Table `docs`: `id` → indexed document (flattened text, body,
   tags, notes, description, collection, flags and dates) plus `articleMtime`, `articleSize`,
   `contentMtime`, `contentSize` and `contentHash`. Table `meta`: cache format version and
   library fingerprint. The library path is not stored as identity: each library
   has its own `.dewdrop/`.
5. **Invalidation.** Any `Service` write updates or removes the entry; an external change
   is detected by `(mtime, size)` during reconciliation. A changed `content.md` with an
   unchanged `article.json` is detected by its own `(mtime, size)`.
6. **Recovery.** If `index.redb` does not open, is corrupt or its version mismatches, it is deleted and
   rebuilt. Settings → Rebuild index forces the deletion. The cache is never synced nor
   exported.

## Budget

| Scenario | Goal |
| --- | --- |
| Hot start with 10,000 bookmarks | < 1.5 s to a usable window |
| Cold start | Non-blocking; visible progress; may exceed 1.5 s |
| Search with 10,000 bookmarks | p95 < 100 ms; worst case < 150 ms |
| Index memory | < 150 MB with 10,000 bookmarks and average content |

The QA gate (`cargo test -p dewdrop-core --release --test performance -- --ignored`) must measure
hot and cold separately; the 1.5 s budget applies to hot.

## Consequences

- New `redb` dependency (pure Rust) in `dewdrop-core`; the no-C constraint is not broken.
- The `index.redb` format is versioned separately from the library format; it affects neither
  `article.json` nor `collections.json`.
- Startup stops being "rebuild everything" and becomes "load and reconcile"; missing cache,
  stale cache, corrupt cache, moved library and hand-deleted articles must be tested.
- The first open after an update may take longer (cold build); the UI says so and does not
  block.
- F7 does not close until the performance gate is green on hot starts.

## Rejected alternatives

- **Only parallelize the scan:** cuts the 7.4 s wall, but still reads all content on
  every start; no headroom for 50,000.
- **Lazy content loading:** whole-body search would stay incomplete until each bookmark is opened;
  contradicts instant search.
- **Per-article cache files:** tens of thousands of files and writes; redb gives one
  database with transactions.
- **SQLite/FTS5:** C dependency, forbidden by the project.
- **Storing the index in `library.json`:** mixes derived data with the source of truth and grows
  without limit.

## References

- QA measurement: 7.39 s startup, 2.8 s scan + 5.3 s read; p95 82 ms, worst case 110 ms.
- [`docs/architecture.md`](../architecture.md) — index and cache.
- [`docs/plan-raindrop-local.md`](../plan-raindrop-local.md) — F7 and budget.
