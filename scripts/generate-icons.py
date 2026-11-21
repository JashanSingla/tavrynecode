#!/usr/bin/env python3
"""Generate platform icons from the Tavryne Code mark.

The source of truth is ``assets/icons/tavryne.svg``. This script redraws the
same geometry with Pillow so the repository does not need an SVG rasteriser in
CI, and writes the PNG, ICO and ICNS files used by the installers.

Run from the repository root:

    python3 scripts/generate-icons.py
"""

from __future__ import annotations

import struct
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
MASTER_SIZE = 1024
SUPERSAMPLE = 4
S = MASTER_SIZE * SUPERSAMPLE
SCALE = S / 128.0

BACKGROUND = (16, 17, 20, 255)
BORDER = (40, 43, 50, 255)
ACCENT_START = (152, 117, 255)
ACCENT_END = (109, 141, 255)
BAR = (109, 141, 255)
BAR_ALPHA = 0.75
DOT = (101, 201, 149, 255)

# SVG path: M30 36h68v14H72v46H56V50H30z
T_POINTS = [
    (30, 36),
    (98, 36),
    (98, 50),
    (72, 50),
    (72, 96),
    (56, 96),
    (56, 50),
    (30, 50),
]
BAR_POINTS = [(84, 68), (98, 68), (98, 96), (84, 96)]


def scaled(points: list[tuple[float, float]]) -> list[tuple[float, float]]:
    return [(x * SCALE, y * SCALE) for x, y in points]


def blend(foreground: tuple[int, int, int], background: tuple[int, int, int], alpha: float):
    return tuple(
        round(f * alpha + b * (1.0 - alpha))
        for f, b in zip(foreground, background, strict=True)
    )


def diagonal_gradient(size: int) -> Image.Image:
    """A top-left to bottom-right gradient, matching the SVG linear gradient."""
    tile = 256
    image = Image.new("RGB", (tile, tile))
    pixels = image.load()
    for y in range(tile):
        for x in range(tile):
            t = (x + y) / (2 * (tile - 1))
            pixels[x, y] = tuple(
                round(start + (end - start) * t)
                for start, end in zip(ACCENT_START, ACCENT_END, strict=True)
            )
    return image.resize((size, size), Image.Resampling.BICUBIC)


def render_master() -> Image.Image:
    image = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)

    draw.rounded_rectangle(
        [0, 0, S - 1, S - 1],
        radius=round(28 * SCALE),
        fill=BACKGROUND,
    )
    draw.rounded_rectangle(
        [round(1 * SCALE), round(1 * SCALE), round(127 * SCALE), round(127 * SCALE)],
        radius=round(27 * SCALE),
        outline=BORDER,
        width=max(1, round(2 * SCALE)),
    )

    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).polygon(scaled(T_POINTS), fill=255)
    gradient = diagonal_gradient(S).convert("RGBA")
    image.paste(gradient, (0, 0), mask)

    bar_fill = (*blend(BAR, BACKGROUND[:3], BAR_ALPHA), 255)
    draw.polygon(scaled(BAR_POINTS), fill=bar_fill)

    radius = 7 * SCALE
    cx, cy = 96 * SCALE, 96 * SCALE
    draw.ellipse([cx - radius, cy - radius, cx + radius, cy + radius], fill=DOT)

    return image.resize((MASTER_SIZE, MASTER_SIZE), Image.Resampling.LANCZOS)


def save_png(master: Image.Image, size: int, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    master.resize((size, size), Image.Resampling.LANCZOS).save(path, "PNG", optimize=True)


def save_ico(master: Image.Image, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    master.save(
        path,
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )


def save_icns(master: Image.Image, path: Path) -> None:
    """Write a modern ICNS container with PNG payloads for every size."""
    entries = [
        (b"icp4", 16),
        (b"icp5", 32),
        (b"icp6", 64),
        (b"ic07", 128),
        (b"ic08", 256),
        (b"ic09", 512),
        (b"ic10", 1024),
        (b"ic11", 32),
        (b"ic12", 64),
        (b"ic13", 256),
        (b"ic14", 512),
    ]

    import io

    payloads = []
    for kind, size in entries:
        buffer = io.BytesIO()
        master.resize((size, size), Image.Resampling.LANCZOS).save(buffer, "PNG", optimize=True)
        data = buffer.getvalue()
        payloads.append(kind + struct.pack(">I", len(data) + 8) + data)

    body = b"".join(payloads)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"icns" + struct.pack(">I", len(body) + 8) + body)


def main() -> None:
    master = render_master()

    for size in (16, 24, 32, 48, 64, 128, 256, 512):
        save_png(
            master,
            size,
            ROOT / "packaging/linux/icons/hicolor" / f"{size}x{size}/apps/tavryne.png",
        )

    svg = (ROOT / "assets/icons/tavryne.svg").read_text()
    scalable = ROOT / "packaging/linux/icons/hicolor/scalable/apps/tavryne.svg"
    scalable.parent.mkdir(parents=True, exist_ok=True)
    scalable.write_text(svg)

    save_png(master, 512, ROOT / "assets/icons/tavryne-512.png")
    save_ico(master, ROOT / "packaging/windows/icon.ico")
    save_icns(master, ROOT / "packaging/macos/icon.icns")

    print("generated PNG, ICO and ICNS icons")


if __name__ == "__main__":
    main()
