#!/usr/bin/env python3
"""Prepare owner-supplied bitmap sheets for Map Engineering.

Requires Pillow (python -m pip install Pillow). Run from the repository root:
    python tools/import_editor_fonts.py /path/to/original/sheets

Defaults to the ignored art/fonts directory. This script does not distribute
the artwork, modify originals, or silently replace existing font files.
"""
import argparse
from pathlib import Path

from PIL import Image

SHEETS = [
    ("shrtfont", ".png", "shrtfont.png", (384, 128)),
    ("hugefont", ".png", "hugefont.png", (768, 384)),
    ("Raptor_Hangar_Silver_Large", ".webp", "raptor_hangar_silver.png", (1257, 78)),
    ("Raptor_Hangar_Neon_Green_Large", ".webp", "raptor_hangar_green.png", (1257, 78)),
    ("Raptor_Hangar_Gold_Large_Sheet", ".webp", "raptor_hangar_gold.png", (1257, 78)),
    ("Raptor_Hangar_Violet_Large", ".webp", "raptor_hangar_violet.png", (1257, 78)),
    ("Raptor_Hangar_Original_Orange_Large", ".webp", "raptor_hangar_orange.png", (1257, 78)),
    ("Raptor_Hangar_Red_Large", ".webp", "raptor_hangar_red.png", (1257, 78)),
]


def prepare(source, size, compressed):
    with Image.open(source) as original:
        if original.size != size:
            raise ValueError(f"{source}: expected {size}, found {original.size}")
        image = original.convert("RGBA")
    # The supplied WebP sheets have opaque black backgrounds with minor
    # compression noise. Keep visible RGB samples, including shaded pixels.
    cutoff = 12 if compressed else 0
    image.putdata([
        (r, g, b, 0 if max(r, g, b) <= cutoff else a)
        for r, g, b, a in image.getdata()
    ])
    return image


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--output", type=Path, default=Path("art/fonts"))
    parser.add_argument("--replace", action="store_true")
    args = parser.parse_args()

    prepared = []
    for stem, extension, filename, size in SHEETS:
        candidates = [args.source / (stem + extension),
                      args.source / (stem + "(1)" + extension)]
        source = next((p for p in candidates if p.is_file()), None)
        if source is None:
            parser.error(f"Missing source sheet: {candidates[0].name}")
        destination = args.output / filename
        if destination.exists() and not args.replace:
            parser.error(f"{destination} already exists; use --replace to overwrite")
        prepared.append((destination, prepare(source, size, extension == ".webp")))

    args.output.mkdir(parents=True, exist_ok=True)
    for destination, image in prepared:
        image.save(destination, format="PNG")
        print(f"{destination}: {image.width}x{image.height}")


if __name__ == "__main__":
    main()
