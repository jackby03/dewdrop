# Contributing to Dewdrop

Thanks for wanting to help. This is a small project and prefers clear, reviewable changes over
huge patches.

## Before you start

- Read [`docs/architecture.md`](https://github.com/jackby03/dewdrop/blob/main/docs/architecture.md) and [`docs/data-format.md`](https://github.com/jackby03/dewdrop/blob/main/docs/data-format.md):
  they explain the two non-negotiable rules — files are the source of truth and data
  must stay exportable.
- For large changes (new format, sync, extension publishing), open an issue first to agree
  on the approach.
- For bugs, include operating system, Dewdrop version, reproduction steps and what
  you expected to happen.

## Environment

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cd extension && pnpm install && pnpm run typecheck && pnpm run build && pnpm test
pip install -r requirements-docs.txt && python scripts/build_docs.py build --strict
```

Detailed instructions live in [`docs/development.md`](https://github.com/jackby03/dewdrop/blob/main/docs/development.md).

## Pull request checklist

- [ ] `cargo fmt --all` applied.
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` clean.
- [ ] `cargo test --workspace` green (plus new tests for whatever you change).
- [ ] If it touches the data format: schema in `shared/schemas/` and `docs/data-format.md` updated.
- [ ] If it touches the API: `docs/api.md` and an integration test.
- [ ] If it touches the extension: `pnpm run typecheck`, `pnpm run build` and `pnpm test` green (tests read `dist/`, build first).
- [ ] If it touches the documentation: `python scripts/build_docs.py build --strict` green and the page linked in the `nav:` of `mkdocs.yml`.
- [ ] If it changes compatibility: update `docs/compatibility.md` with what you actually
  tested.

## Style

- Code, type names, technical comments, UI, user messages, documentation and commit
  messages: **English**.
- No `unwrap()` in production code (except constant CSS selectors). Errors carry
  context and a stable `code()`.
- Every file write goes through `fsutil::write_atomic`.
- Articles never depend on the database or the index: if you add something derived, it must be
  rebuildable.

## Commits

Imperative messages with a scope, for example:

```text
core: preserve unknown fields when rewriting article.json
app: fix the search box focus when the window opens
ext: only send HTML when the user enables it
docs: document the library.json conflict
```

## Contribution license

By sending a pull request you agree that your contribution is distributed under the project's
AGPL-3.0 license, and you confirm you have the right to do so.
