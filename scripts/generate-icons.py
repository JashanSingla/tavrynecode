#!/usr/bin/env python3
"""Generate platform icons from the Tavryne Code mark.

``assets/icons/tavryne.svg`` is the editable source of truth and
``assets/icons/tavryne-512.png`` is its high-resolution raster master. This
script uses the raster master so the repository does not need an SVG
rasteriser in CI, and writes the PNG, ICO and ICNS files used by the
installers.

Run from the repository root:

    python3 scripts/generate-icons.py
"""

from __future__ import annotations

import struct
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
MASTER = ROOT / "assets/icons/tavryne-512.png"


def load_master() -> Image.Image:
    with Image.open(MASTER) as image:
        master = image.convert("RGBA")
    if master.width != master.height:
        raise SystemExit(f"icon master must be square: {MASTER}")
    return master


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
    master = load_master()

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

    save_ico(master, ROOT / "packaging/windows/icon.ico")
    save_icns(master, ROOT / "packaging/macos/icon.icns")

    print("generated PNG, ICO and ICNS icons")


if __name__ == "__main__":
    main()
