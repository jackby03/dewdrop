#!/usr/bin/env python3
"""Generate the Open Pocket icons.

The mark is a warm "pocket" with a bookmark inside: it reads at 16 px and matches
the palette used by the desktop app (``crates/pocket-app/src/theme.rs``).

Usage: python scripts/make_icons.py
"""

from __future__ import annotations

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
PAPER = (246, 241, 231, 255)
INK = (31, 27, 22, 255)
RUST = (180, 85, 45, 255)
RUST_DARK = (140, 62, 32, 255)
CREAM = (255, 250, 242, 255)

APP_ASSETS = ROOT / "crates" / "pocket-app" / "assets"
EXTENSION_ICONS = ROOT / "extension" / "icons"


def rounded_pocket(size: int, *, background: tuple[int, int, int, int] | None) -> Image.Image:
    """Draw the icon at 4x and downsample for clean edges."""
    scale = 4
    canvas = size * scale
    image = Image.new("RGBA", (canvas, canvas), background or (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)

    margin = canvas * 0.08
    radius = canvas * 0.26
    draw.rounded_rectangle(
        [margin, margin, canvas - margin, canvas - margin],
        radius=radius,
        fill=RUST,
    )

    # Bookmark: a cream rectangle with a notch cut out of the bottom.
    book_w = canvas * 0.30
    book_h = canvas * 0.44
    book_x = (canvas - book_w) / 2
    book_y = canvas * 0.26
    notch = book_h * 0.28
    draw.rectangle([book_x, book_y, book_x + book_w, book_y + book_h], fill=CREAM)
    draw.polygon(
        [
            (book_x, book_y + book_h),
            (book_x + book_w / 2, book_y + book_h - notch),
            (book_x + book_w, book_y + book_h),
        ],
        fill=RUST,
    )

    return image.resize((size, size), Image.LANCZOS)


def main() -> None:
    APP_ASSETS.mkdir(parents=True, exist_ok=True)
    EXTENSION_ICONS.mkdir(parents=True, exist_ok=True)

    rounded_pocket(256, background=PAPER).save(APP_ASSETS / "icon-256.png")
    rounded_pocket(64, background=None).save(APP_ASSETS / "icon-64.png")
    rounded_pocket(64, background=PAPER).save(ROOT / "docs" / "icon.png")

    for size in (16, 32, 48, 128):
        rounded_pocket(size, background=None).save(EXTENSION_ICONS / f"icon{size}.png")

    print(f"iconos generados en {APP_ASSETS} y {EXTENSION_ICONS}")


if __name__ == "__main__":
    main()
