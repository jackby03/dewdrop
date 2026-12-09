# open-raindrop team

!!! note "Historical document"
    It describes the team organization during the F0–F8 plan (it includes the
    `pocket` CLI, retired after 1.0.0). Kept as a record; to contribute today, follow [Contributing](contribuir.md).

## Goal

Turn this Open Pocket fork into an open-source local copy of Raindrop.io.
The source of truth is [`plan-raindrop-local.md`](plan-raindrop-local.md); any
scope change is agreed with the user and reflected there.

## Roles

| Agent | Owns | Writes in | Does not do |
|---|---|---|---|
| Raindrop Tech Lead | Architecture, v2 model, roadmap and review | `docs/`, ADRs, diff reviews | Implement unasked |
| Raindrop Core and data | Model, collections, highlights, search, migration, import/export | `crates/dewdrop-core`, `shared/fixtures` | API, UI |
| Raindrop API and server | Local v2 API, v1 compatibility, CLI | `crates/dewdrop-server`, `crates/pocket-cli` | Core, UI |
| Raindrop desktop UI | Layout, views, details, shortcuts, drag and drop | `crates/dewdrop-app` | Core, API |
| Raindrop extension | Popup, content scripts, context menu, shortcut | `extension/` | Core, API |
| Raindrop QA | Tests, CI, fixtures and performance | Tests, scripts and CI workflows | Fix production |

## Per-phase flow

1. The user picks the goal; the Orchestrator turns it into a package and sends it to the Tech Lead.
2. The Tech Lead defines scope, files, dependencies and acceptance criteria.
3. The Orchestrator hands out the work to the owners. Each uses their branch or worktree and does not
   touch another's files without agreement.
4. Each delivery includes branch, files, tests and risks. QA runs the full gate and
   reproduces failures.
5. The Tech Lead reviews the diff; the user approves the merge.
6. Plan and CHANGELOG are updated, and the phase closes.

## Rules

- One active phase at a time; the next does not open until the previous closes.
- One owner per file. Shared changes (`Cargo.toml`, `shared/schemas`) are coordinated
  by the Tech Lead.
- No direct commits to `main`; branches named `phase-N/description`.
- `/v1/articles` and the v1 library keep working throughout 1.x.
- Migrations carry a backup and a test over a real v1 library.
- No C dependencies, no telemetry and no network except on explicit action.
- UI in English; code, formats and schemas in English.
- The user's real library is never touched without a backup.
- Secrets and tokens stay out of the repository.
- Every delivery states how it was tested and what could not be tested.

## Quality gates

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`, extension typecheck and build, HTTP smoke test and round-trip
fixtures. Performance target: 10,000 bookmarks, search under 100 ms.

## Status

- Team created on 5 December 2026; baseline closed.
- Approved scope: **full 1.0 (F0–F8)**.
- **F0 closed:** v2 model, [ADR 0001](adr/0001-formato-v2.md), article and
  collection schemas, and migration documented.
- **F1 closed:** complete v2 core, v2 API and CLI, real migration of 275 bookmarks with no losses.
- **F2/F4/F5/F6 delivered:** complete desktop UI, highlights, Raindrop import/export and
  extension 0.4.0.
- **F7 closed on performance:** `redb` index; 10,000 bookmarks hot in 202-236 ms and
  search p95 of 63 ms. Cold start 7.1 s, non-blocking.
- **Version:** workspace `0.4.0`; `1.0.0` at F8.
- **Pending at F8:** onboarding, final docs, screenshots, backups and release.
- **Pending QA:** manual UI and extension testing in real browsers.
- v2 work checkpoint on branch `fase-2/raindrop-v2`; no remote configured.
