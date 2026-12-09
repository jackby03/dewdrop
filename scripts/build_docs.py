#!/usr/bin/env python3
"""Build or serve the MkDocs site, syncing the generated pages first.

Three nav pages live elsewhere in the repo and are the single source of
truth there, so they are copied into ``docs/`` (git-ignored) before MkDocs
runs:

    CHANGELOG.md          -> docs/changelog.md
    CONTRIBUTING.md       -> docs/contribuir.md
    extension/README.md   -> docs/extension.md

Usage:
    python scripts/build_docs.py                 # mkdocs build
    python scripts/build_docs.py build --strict  # strict build (CI)
    python scripts/build_docs.py serve           # local preview
    python scripts/build_docs.py clean           # remove generated pages
"""

from __future__ import annotations

import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DOCS = ROOT / "docs"

GENERATED = {
    ROOT / "CHANGELOG.md": DOCS / "changelog.md",
    ROOT / "CONTRIBUTING.md": DOCS / "contribuir.md",
    ROOT / "extension" / "README.md": DOCS / "extension.md",
}


def sync() -> None:
    for source, target in GENERATED.items():
        if not source.is_file():
            raise SystemExit(f"build_docs: missing source file {source}")
        shutil.copyfile(source, target)


def clean() -> None:
    for target in GENERATED.values():
        target.unlink(missing_ok=True)
    site = ROOT / "site"
    if site.is_dir():
        shutil.rmtree(site)


def main(argv: list[str]) -> int:
    if argv and argv[0] == "clean":
        clean()
        return 0
    sync()
    command = [sys.executable, "-m", "mkdocs", *(argv or ["build"])]
    if "-f" not in command and "--config-file" not in command:
        command += ["-f", str(ROOT / "mkdocs.yml")]
    return subprocess.call(command, cwd=ROOT)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
