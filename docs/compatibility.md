# Compatibility

Compatibility matrix for a local-first bookmark manager. This document states **what has actually been tested**. "Untested" does not mean "does not work": it means nobody has verified it in this repository and it must not be advertised as supported.

Last updated: 2026-12-05 (extension 0.4.0).

## Operating systems

| System                      | Desktop app   | Local API | Notes |
| --------------------------- | ------------- | --------- | ----- |
| Windows 11 (build 26300)    | ✅ tested      | ✅        | Build, 191 `dewdrop-core` tests, 25 API tests (including the real HTTP test), UI screenshots and **real imports from Chrome (126 bookmarks) and Brave (121) profiles**. |
| Windows 10 (21H2 or later)  | ⏳ expected    | ⏳        | Same code, and no WebView is involved (egui draws with glow/OpenGL). Unverified. |
| Linux (Ubuntu 24.04)        | ⏳ expected    | ✅        | CI builds and runs the tests on `ubuntu-latest`; the window has not been tested by hand. Requires the system OpenSSL. |
| macOS (13+)                 | ⏳ expected    | ⏳        | Untested. CI does not include macOS. |

Requirements: Rust 1.92 or later to build, Git 2.20 or later to sync (optional),
OpenGL 3.3 or later for the window (any machine from the last decade).

## Browsers

| Browser        | Minimum version | Status                                                        |
| ---------------- | -------------- | ------------------------------------------------------------- |
| Chrome           | 114            | 🟡 loaded in headless Chrome 146 (popup and simulated API); manual test with the app still pending |
| Microsoft Edge   | 114            | 🟡 same engine as Chrome; real load still pending                |
| Brave / Vivaldi  | Chromium 114+ based | 🟡 same manifest, untested                     |
| Firefox          | 121            | 🟡 alternate manifest included (`manifest.firefox.json`), untested |
| Safari           | —              | ⛔ not supported in the MVP (requires different packaging and permissions) |

Legend: ✅ tested · 🟡 partly verified or manual test pending · ⏳ expected · ⛔ not supported.

What "contract verified" means: the exact requests the extension makes (including the
`Origin: chrome-extension://…` header and the private-network preflight) are tested against a real API in
`crates/dewdrop-server/tests/http_smoke.rs`. What remains is completing the checklist in
[`extension-dev-mode.md`](extension-dev-mode.md#manual-checklist) in each browser with
the real app.

In the extension 0.4.0 review (5 Dec 2026) 35 automatic contract, model and packaging
tests were added, and an end-to-end popup test ran in headless Chrome 146 over
CDP: the extension loaded without exceptions, read collections, tags and the selection from a local
page, saved with collection/tags/note, created a highlight and reused `PATCH` when saving again
against a simulated API. The real app and the manual checklist in Chrome, Edge, Brave and Firefox are still
pending.

## How to update this table

1. Complete the manual checklist in the browser and system concerned.
2. Change the status and add the date and tested version.
3. If something fails, open an issue instead of marking the browser as compatible.
