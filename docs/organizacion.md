# Automatic organizing

Dewdrop includes a **deterministic** organizer: it uses no AI and no network, and its rules are explainable. It takes you from a pile of bookmarks (or browser folders left over from an import) to a stable taxonomy.

## What it does

1. **Turns legacy folders** into a common hierarchy: `hacking` and `hacks` → `Security/Hacking`,
   `programming` and `dev` → `Development/Programming`, `qatu` → `Projects/Qatu`, etc.
2. **Reclassifies** bookmarks sitting in generic folders (`common`, `hidden`, `Others`) or in no folder, using the domain and, if there is no match, words from the title.
3. **Splits the big blocks**: inside security it distinguishes `Platforms` (HackTheBox,
   TryHackMe…), `Tools` (PortSwigger, HackTricks, GTFOBins…), `Certifications`
   (CompTIA, EC-Council…) and `CTF`.
4. **Detects exact duplicates** by comparing the normalized URL: no `www.`, no scheme, no
   fragment, no tracking parameters (`utm_*`, `fbclid`, `gclid`, `pli`…), no trailing slash and the remaining parameters sorted.
5. It leaves your own folders it does not recognize untouched: a folder whose name is not in the rules is kept as it is.

## How to use it

In the app: **Health → Organize automatically (N)**. It shows how many changes it proposes; clicking applies them. Duplicates are deleted separately, group by group, from the same Health page.

The operation is idempotent: if everything is already applied, it reports **0 changes**.

## Before applying

The organizer **moves** folders and, from Health, you can **delete** duplicates. Make a backup first:

**Settings → Data → Backup…** (or copy the whole library folder).

## What it does not touch

- It does not delete "similar" duplicates (same title, different URL): only ones that normalize to the same URL. Similar ones are reviewed by hand in *Health*.
- It does not modify tags, notes or favorites.
- It does not download anything or check whether links are still alive.
