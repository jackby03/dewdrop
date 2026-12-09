# Privacy

Dewdrop is a bookmark manager with no accounts, no telemetry and no servers of its own. This page describes exactly what is stored, where, and what leaves your machine.

## What is stored and where

| Data                                                   | Location                                                      |
| ------------------------------------------------------ | -------------------------------------------------------------- |
| Articles (metadata + Markdown + optional HTML)       | The library folder you choose (`Documents/Dewdrop` by default; if `Documents/Open Pocket` from an earlier version exists, it keeps being used). |
| Notes, tags, statuses, favorites                   | In each article's `article.json` (inside the library). |
| Library address, port, token, sync settings and panel state | The system configuration file (`%APPDATA%\dewdrop\config.json` on Windows, `~/.config/dewdrop/config.json` on Linux). |
| State of the last synchronization                     | `.dewdrop/sync-state.json`, inside the library.        |
| Extension address, token and preferences        | The browser's `chrome.storage.local`.                           |
| Imported bookmarks                                  | Only **read** from the browser's file; the original is not modified. |

The configuration is **not** synced and does **not** live in the library: if you share your library,
you do not share the token.

## What leaves your machine

- **Article downloads**: when you save a URL, the app makes an HTTP request to the original site with an identifiable `User-Agent`
  (`Mozilla/5.0 (compatible; Dewdrop/<version>; +https://github.com/jackby03/dewdrop)`). The
  site sees your IP, as with any visit.
- **Git synchronization**: if you set it up, the library files go to the repository
  of your choice (GitHub, GitLab, your server). That provider's policies apply there.
- **Nothing else.** There is no analytics, no update check, no "pings" to the project.

The extension **only** talks to `http://127.0.0.1` and `http://localhost` (declared in
`host_permissions`). It cannot contact any other server, not even the project's: no such server exists.

## The local API token

- It is generated on first start from 24 random bytes (48 hexadecimal characters).
- It is shown in **Settings → Local API**, where you can copy or renew it.
- It exists so a web page open in the browser cannot read or write your library.
- It can be rotated at any time; you will also need to update it in the extension.

The API listens on loopback only. Dewdrop rejects any other address at startup
(`0.0.0.0`, a LAN IP or a domain name).

## What the extension sends

| Data                        | Sent?                                              |
| --------------------------- | ------------------------------------------------------- |
| Tab URL           | Yes, always.                                            |
| Tab title        | Yes.                                                     |
| Selected text          | Yes, if there is a selection.                                   |
| Full page HTML  | Only if you enable "Also send the HTML" in Options.   |
| History, cookies, open tabs | No.                                            |

The extension does not run in the background: it does not watch your browsing. It only acts when you click the
icon and the save button.

## A private repository is not encrypted

If you sync with GitHub or GitLab, a private repository limits who can read it, but the
provider and anyone with account access can see its contents in clear text. Dewdrop does not
encrypt the library. If you need encryption, use `git-crypt`, an encrypted volume or your own
server.

## Deleting everything

1. **An article**: **More → Delete article** menu (deletes its folder).
2. **The library**: delete the whole folder. The files are self-contained; there is nothing else
   to delete.
3. **The configuration and token**: delete `config.json` (see table above). A new one will be generated
   when you reopen the app.
4. **The extension**: remove it from the browser; its settings disappear with it.
5. **The remote repository**: delete it (or its history) at your provider.

## Data that is never collected

- There are no user or device identifiers.
- There is no "learn more" tracking or tracked links in the UI.
- Errors are not sent to any service; errors are written to the local log
  (`RUST_LOG=info`, to the console by default) and shown in the UI itself.

## Minors and sensitive content

The program needs no account and captures nothing on its own, but it stores what you ask it to. If
you save sensitive content, bear in mind that the copy sits in clear text on your disk and, if you enable
sync, in your repository.
