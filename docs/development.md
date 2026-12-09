# Development

Dewdrop is a bookmark manager written in Rust (desktop app and local API)
with a WebExtensions extension in TypeScript.

## Requirements

| Tool | Version        | For                                   |
| ----------- | -------------- | ------------------------------------------ |
| Rust        | 1.92 or later | App, API and tests.                |
| Node.js     | 20 or later   | Building the extension.                     |
| pnpm or npm  | any recent one | Extension dependencies (`typescript`, `@types/chrome`). |
| Git         | 2.20 or later | Sync tests and real use (optional). |
| OpenSSL     | system        | Linux only: `libssl-dev` for `native-tls`. |

No C compiler, CMake or NASM is needed: the dependency tree is pure Rust plus the
system TLS library (see [`architecture.md`](architecture.md#compilation-without-native-dependencies)).

## Everyday commands

```bash
# Check and test everything
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Desktop app (opens the window and the local API)
cargo run -p dewdrop-app

# Extension
cd extension
pnpm install
pnpm run typecheck
pnpm run build          # or build:firefox; tests read dist/, build first
pnpm test

# Full gate (format, clippy, tests, extension)
pwsh -NoProfile -File scripts/qa-gate.ps1
```

## Structure

```text
crates/
  dewdrop-core/      library, extraction, index, sync, import/export
    src/model.rs      Article + Status (article.json format)
    src/library.rs    atomic library read/write
    src/extract/      download and optional text extraction
    src/browser_bookmarks.rs  Chrome/Edge/Brave import
    src/ai.rs         OpenAI-compatible client and organizing engine
    src/index.rs      in-memory index and ranking
    src/sync/         Git: init, commit, fetch, merge, push
    src/import_export.rs
    src/service.rs    facade used by the window and the API
    src/config.rs     configuration and token
  dewdrop-server/    axum API (loopback, token, CORS) + integration tests
  dewdrop-app/       eframe/egui window
    src/app.rs        state, actions and background jobs
    src/ui/sidebar.rs sidebar: views, nested collections and tags
    src/ui/content.rs list, simple and grid views; selection and order
    src/ui/details.rs editable details, cover, collection, tags and highlights
    src/ui/highlights.rs global highlights page
    src/ui/dialogs.rs settings, duplicates and AI
    src/ui/modals.rs  new bookmark, collections, confirmations and shortcuts
    src/theme.rs      palette and typography
shared/
  schemas/          JSON Schema for article.json, config and export
  fixtures/         real HTML pages for tests and demos
extension/          WebExtensions MV3 in TypeScript
scripts/            quality gate and icons
docs/               this documentation
```

## Tests

- **`dewdrop-core`** (191 tests): format round trips, atomic writes, tag
  normalization, fixture extraction, Markdown conversion, index and ranking, import/export and
  real Git sync against temporary bare repositories (including conflict detection and
  offline mode).
- **`dewdrop-server`** (25 integration tests): router run in-process with
  `tower::ServiceExt::oneshot`, plus `http_smoke.rs`, which starts the real server on an
  ephemeral port and verifies the extension contract (token, CORS, private-network header and save,
  search, collection, highlight and trash flows).
- **`dewdrop-app`**: unit tests for view/sort labels, fallback covers and URL
  utilities.

Git tests skip themselves when `git` is unavailable. File tests use temporary
directories, so they never touch your library.

## Adding a field to the format

1. `model.rs`: add the field with `#[serde(default)]` and a camelCase name.
2. `library.rs`: include it in `save_article`/`save_metadata` where it applies.
3. `shared/schemas/article.schema.json`: update the schema.
4. `docs/data-format.md`: document type, requiredness and default value.
5. `index.rs`: if it must be searchable, add it to the `haystack` and the ranking.
6. Add a round-trip test proving JSON without the field still loads.

## Adding an endpoint

1. `dewdrop-server/src/lib.rs`: handler + route + response type (`camelCase`).
2. Reuse `Service`; if it is slow, wrap it in `blocking(...)`.
3. Document the route in [`api.md`](api.md) with an example and its error code.
4. Add a test in `crates/dewdrop-server/tests/api.rs`.

## Conventions

- Code, type names, technical comments, UI, documentation and commit messages: **English**.
- `rustfmt` with `max_width = 100`; `clippy` with the workspace lints (`all`) and `-D warnings` in CI.
- `dewdrop-core` errors carry context and a stable `code()`; never `unwrap` in
  production code (allowed for constant CSS selectors and in tests).
- File writes are always atomic (`fsutil::write_atomic`).

## Debugging

```bash
# App logs
RUST_LOG=debug cargo run -p dewdrop-app

# The API by hand
curl -s http://127.0.0.1:47821/v1/health -H "Authorization: Bearer $TOKEN"

# Look at the library files
find "Documents/Dewdrop" -maxdepth 3 -type f
```

The window has a capture mode to review the UI without clicking:

```bash
cargo run -p dewdrop-app -- --library .dsh-tmp/demo/library --no-api \
  --screenshot .dsh-tmp/demo/shot.png
# --dialog add|settings to capture dialogs
```

## Documentation (website)

The documentation is published to GitHub Pages with MkDocs + Material
([`mkdocs.yml`](https://github.com/jackby03/dewdrop/blob/main/mkdocs.yml) at the root). Each page's source is the usual
Markdown; three pages are generated on the fly from files
that live outside `docs/` (`CHANGELOG.md`, `CONTRIBUTING.md` and
`extension/README.md`), so they are never duplicated by hand.

```bash
pip install -r requirements-docs.txt

python scripts/build_docs.py serve              # http://127.0.0.1:8000
python scripts/build_docs.py build --strict     # as in CI: broken link = error
python scripts/build_docs.py clean              # removes the generated copies and site/
```

Do not use bare `mkdocs serve`: without the sync step the three generated pages are missing. If you add a page to `docs/`, link it in the
`nav:` of `mkdocs.yml` or the strict gate will fail on the omitted file.
Deployment is the `.github/workflows/pages.yml` workflow (source:
*GitHub Actions* in Settings → Pages).

## Before submitting a change

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
(cd extension && pnpm run typecheck && pnpm run build && pnpm test)
python scripts/build_docs.py build --strict
```
