# Syncing with GitHub and GitLab

Sync your **bookmark** library with a Git repository. Syncing is **optional** and uses a Git repository of your choice. Dewdrop hosts nothing and stores no credentials: it relies on your system Git, with the credential manager or SSH key you already use.

> A **private** repository limits who can access it, but it does **not encrypt** the files. If the
> content is sensitive, use a private repository and encrypt the folder yourself (for example with
> `git-crypt` or an encrypted volume); Dewdrop does not do it for you.

## Requirements

- Git 2.20 or later on the `PATH`.
- An empty or existing repository, yours, with write permission.
- Credentials configured **outside** Dewdrop:
  - HTTPS: Git Credential Manager (Windows/macOS) or `git config credential.helper`.
  - SSH: `ssh-agent` with the key added and the remote in `git@github.com:user/repo.git` format.

Dewdrop rejects URLs with an embedded username or password (`https://user:token@…`) so that
the secret never ends up in `config.json` or in the library.

## Configuring

From the app: **Settings → Sync** (provider, remote, branch, automation).

You can also sync with a local or network repository (`D:\backup\library.git`): relative
paths are turned into absolute paths when saved.

## What is synced

| Path                                  | Synced?                                   |
| ------------------------------------- | ------------------------------------------------- |
| `articles/<id>/article.json`          | Yes                                                |
| `articles/<id>/content.md`            | Yes                                                |
| `articles/<id>/original.html`         | Only if `sync.includeOriginalHtml` is on    |
| `library.json`, `.gitignore`          | Yes                                                |
| `.dewdrop/`                       | No (local state)                                 |
| Articles with `syncExcluded: true`    | No                                                |

`.gitignore` contains a block delimited by `# dewdrop-sync` that Dewdrop rewrites on
every sync; your own lines are preserved. Files that stop being included are
untracked with `git rm --cached` (they stay on disk).

## What a sync does

1. **Prepares the repository** if it does not exist: `git init`, configured branch, `core.autocrlf=false` and
   `commit.gpgsign=false` (so a system with mandatory signing does not break the flow).
2. **Writes the exclusion rules** and untracks whatever is excluded.
3. **Commits** the local changes with a message like
   `Dewdrop: 3 file(s) updated (2026-12-04T12:00:00Z)`.
4. **Fetches** (`git fetch --prune origin`). If it fails, that counts as being offline: the
   local commit stays pending and is retried later. Nothing is lost.
5. **Merges** the remote changes with `git merge --allow-unrelated-histories` (needed the
   first time a repository and a library share no history).
6. **Pushes** with `git push --set-upstream origin HEAD:<branch>`. It **never** uses `--force`.

## Conflicts

If the merge produces conflicts:

- `git merge --abort` runs, so the local copy is **not** modified;
- the operation returns the list of conflicting files and an explicit message;
- the UI shows it in Settings → Sync and in the bottom bar;
- the conflicting files are listed in the notice.

Manual resolution:

```bash
cd "my library"
git status                 # conflicting files
# resolve by hand, usually pick one version of article.json
git add .
git commit -m "Resolve notes conflict"
```

Then sync again from **Settings → Sync**.

The usual cause is two devices editing the **same** `article.json` (notes, tags or
status). Editing different articles never conflicts: each article is a uniquely named folder.

## Excluding articles

- **Per article**: in the reader, **More → Exclude from sync** menu (`syncExcluded` field). It
  disappears from the repository on the next sync and stays on your disk.
- **Original HTML**: Settings → Sync → *Include the original HTML*. Off by
  default.
- **Everything**: Settings → Sync → delete the remote. The local library is untouched.

## Automatic sync

Off by default. If you turn it on, the app tries to sync every
`intervalMinutes` (30 by default) while it is open and a remote is configured. It never
turns itself on and never runs without a remote.

## First sync with a repository that already has content

Two options:

1. **Recommended:** clone the repository as your library and point Dewdrop at it.
   ```bash
   git clone git@github.com:your-user/dewdrop-library.git "Documents/Dewdrop"
   ```
2. **Merge:** if you already have local articles, the first sync merges with
   unrelated histories. If `library.json` or `.gitignore` collide, it aborts and you will have to
   resolve it by hand (articles, with unique names, do not collide unless they are the same one).

## Checking it works

**Settings → Sync** shows the status without touching the network.

```bash
# See what is in the remote after a sync
git --git-dir=D:\backup\library.git ls-tree -r --name-only main
```

The `dewdrop-core` tests spin up local bare repositories and verify: first push,
sync between two devices, conflict detection without overwriting, offline
operation and exclusions.

## Known limitations

- There is no automatic conflict resolution: that is deliberate.
- Neither Git LFS nor its own encryption is used.
- Syncing is whole-file: two simultaneous edits to the notes of the same
  article need manual intervention.
- Article renames do not exist (the `id` is immutable), which avoids conflicting renames at the price of not reorganizing folders.
