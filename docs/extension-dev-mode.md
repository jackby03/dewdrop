# Installing the extension in development mode

The extension saves the current tab's link to your bookmark library, with a collection,
tags and a note, and can highlight your selection. It ships **with its source code**: it is not
published to stores and loads from `extension/dist` in the browser's developer mode.

## 1. Build the extension

Requirements: Node.js 20 or later and pnpm (or npm).

```bash
cd extension
pnpm install
pnpm build            # Chromium: Chrome, Edge, Brave, Vivaldi, Opera
# pnpm build:firefox  # Firefox manifest
```

The result lands in `extension/dist/`:

```text
dist/
  manifest.json
  background.js
  popup.html  popup.js
  options.html  options.js
  api.js  capture.js  config.js
  messages.js  model.js  storage.js
  styles.css
  icons/icon16.png … icon128.png
```

## 2. Load it in the browser

### Chrome, Edge, Brave, Vivaldi

1. Open `chrome://extensions` (or `edge://extensions`).
2. Turn on **Developer mode**.
3. **Load unpacked** → select `extension/dist`.
4. Pin the icon in the toolbar if you want it handy.

### Firefox

1. `pnpm build:firefox` (uses `manifest.firefox.json`).
2. Open `about:debugging#/runtime/this-firefox`.
3. **Load Temporary Add-on** → choose `extension/dist/manifest.json`.

Temporary Firefox extensions disappear when the browser closes: you have to load them again.
That is expected in development mode and needs no signing.

## 3. Connect to the app

1. Open Dewdrop (`cargo run -p dewdrop-app` or the built binary).
2. Go to **Settings → Local API** and check it is enabled.
3. Copy the **address** (`http://127.0.0.1:47821`) and the **token**.
4. In the extension: right-click → **Options** (or the *Extension settings* link in the popup).
5. Paste the address and token and click **Test connection**. It should answer
   "Connected to Dewdrop X.Y.Z: N articles" and, in versions with the v2 API, the number of
   collections.

If the port is busy, the app warns in the bottom bar and in Settings; change the
port and restart the API from Settings → Local API.

## 4. Using it

### Saving with collection, tags and note

1. Open the page you want to save.
2. Click the Dewdrop icon (or **Alt+Shift+S**).
3. Pick the **collection** from the dropdown (recent ones come first and there is search). If you
   pick none, a new bookmark is saved to **Unsorted** and one that already existed keeps
   its collection; the popup shows that collection when it opens.
4. Type comma-separated tags; below you get suggestions from the ones you already use. Add a
   short **note** if you want.
5. Click **Save to my library**. The bookmark appears in the Dewdrop window within a few
   seconds (the app refreshes itself).

If the page was already saved, the extension updates title, tags, note and collection with
`PATCH`: it does not rewrite the content or create a duplicate.

### Highlighting a selection

1. Select text on the page.
2. Open the popup: you will see the selection and a row of colors. Pick a color and click
   **Save and highlight selection** (or use **Alt+Shift+H**).
3. If the bookmark did not exist, it is created; the highlight stays attached to it. Repeating the same selection
   does not create a duplicate highlight.

### Context menu

Right-click the page → **Dewdrop**:

- **Save this page**: new bookmarks go to **Unsorted** and existing ones
  keep their collection. Default tags are applied.
- **Save and highlight selection**: only appears when text is selected.
- **Open settings**.

The background service shows a notice on the page itself and a check on the icon; if the
page does not allow injection (for example `chrome://`), the check or error sign stays on the
icon.

## Permissions and why

| Permission         | Use                                                                    |
| --------------- | ---------------------------------------------------------------------- |
| `activeTab`     | Read the current tab **only** when you click the icon, a shortcut or the context menu. |
| `scripting`     | Inject the function that reads title, selection and (optionally) the HTML, and the saved notice. |
| `storage`       | Save the address, token, your preferences and recent collections. |
| `contextMenus` / `menus` | Add the "Save this page" and "Save and highlight selection" actions to the context menu (Chromium uses `contextMenus`; Firefox, `menus`). |
| `host_permissions` `http://127.0.0.1/*`, `http://localhost/*` | Talk to the local app. |

There are no permanent content scripts, no permissions over websites, no analytics, and no
requests to project servers.

## What it cannot do

- Save browser-internal pages (`chrome://`, `about:`, `edge://`, the extension
  store): the browser forbids injecting code there. The popup shows a clear error.
- Save PDFs or videos: the HTML is not readable; the link is saved if the page allows it.
- Bypass paywalls, logins or site restrictions. That is out of scope.
- Extract the article by itself: the desktop app does that, downloading and converting. The extension only sends the URL (and optionally the already-loaded HTML).

## Updating after a change

```bash
cd extension
pnpm build
```

And in `chrome://extensions`, click the reload button on the extension card. On Firefox,
load the temporary add-on again.

## Testing the contract without a browser

`pnpm build && pnpm test` runs the contract tests with a mocked `fetch`: routes,
headers, save body, fallback to `/v1/articles`, highlights and 401 errors. It also checks the
manifest and the popup structure.

The `crates/dewdrop-server/tests/http_smoke.rs` test replays the extension's requests (with
`Origin: chrome-extension://…`, preflight included) against a real API. It is the quick way to
check the backend still accepts what the extension sends.

## Manual checklist

Before calling a version good, in each browser you want to declare compatible:

- [ ] The extension loads without errors on the extensions page.
- [ ] "Test connection" answers with the version, the article count and the collection count.
- [ ] The popup shows the collections and the recent ones after saving.
- [ ] Collection search filters by nested path.
- [ ] Suggested tags are added when clicked and are not duplicated.
- [ ] Saving with collection, tags and note ends in "Saved to your library".
- [ ] Saving again without touching the collection does not move an existing bookmark out of its collection.
- [ ] The bookmark appears in the app window without restarting it, in the chosen collection.
- [ ] Save and highlight creates a highlight visible in the bookmark's details.
- [ ] Repeating the same highlight does not create a duplicate.
- [ ] The context menu saves the page and highlights the selection.
- [ ] Alt+Shift+S saves and Alt+Shift+H highlights the selection.
- [ ] Saving the same page twice does not duplicate the bookmark.
- [ ] Saving with the app closed shows a comprehensible error ("Could not connect").
- [ ] With a wrong token the error says the token is invalid.
- [ ] A `chrome://settings` page shows an error and does not break the extension.
- [ ] With "Also send the HTML" on, a page that requires a session is saved with content.
- [ ] Against a v1 app (no `/v1/bookmarks`), saving still works and the popup warns that there are no
      collections or highlights.

The results of these tests are recorded in [`compatibility.md`](compatibility.md).
