# Dewdrop Extension

WebExtensions (Manifest V3) in TypeScript with no bundler: `tsc` compiles the modules and
`build.mjs` copies the manifest, HTML, styles, and icons.

```bash
pnpm install
pnpm run typecheck
pnpm build            # Chromium
pnpm build:firefox    # Firefox
pnpm build && pnpm test  # contract, model, and packaging
```

Output is written to `dist/`, ready for **Load unpacked** (Chrome/Edge/Brave) or
**Load Temporary Add-on** (Firefox).

Full guide, permissions, and manual checklist:
[`../docs/extension-dev-mode.md`](https://github.com/jackby03/dewdrop/blob/main/docs/extension-dev-mode.md).

## What it does

- 380 px popup with **collection** picker (recent and search), **tags** with
  suggestions, short **note**, and two actions: save, or save and highlight the
  selection.
- **Context menu** with "Save this page" and "Save and highlight selection".
- Shortcuts **Alt+Shift+S** (save) and **Alt+Shift+H** (save and highlight).
- Local API connection status, clear banner when the app is closed, and **Retry**
  button.
- v1 compatibility: if the app does not expose `/v1/bookmarks`, saving falls back to
  `/v1/articles`; collections and highlights are reported as unavailable.

## Code map

| File               | Responsibility                                                         |
| ------------------ | ---------------------------------------------------------------------- |
| `src/config.ts`    | Settings (`chrome.storage.local`), tags, colors, and normalization.    |
| `src/api.ts`       | Local v2 API client, typed errors, and `/v1/articles` fallback.        |
| `src/capture.ts`   | Function injected into the page (serialized, no imports).              |
| `src/background.ts`| Service worker: capture, saving, context menu, shortcuts, and status.  |
| `src/messages.ts`  | Message contract between popup and service worker.                     |
| `src/model.ts`     | Pure logic: collection tree, suggestions, and deduplication.           |
| `src/storage.ts`   | Recent collections and last used collection.                           |
| `src/popup.ts`     | Save popup UI (380 px).                                                |
| `src/options.ts`   | Connection, token, optional HTML, default tags, and highlight color.   |

The extension only talks to `http://127.0.0.1` and `http://localhost`; there is no remote
project server. There are also no permanent content scripts: capture is injected only when
the user saves.
