#!/usr/bin/env python3
"""Draws the built-in Team versus map, assets/maps/versus.lvl.

Our own map (Gigamon's teamversus.lvl can't be shipped: GPLv2 only). A
closed square of 640 x 640 tiles round the middle; whatever stands on one
side stands turned round on the other, so no team has the better half.
Start spots are map regions: tv0_1, tv0_2 (freq 0) and tv1_1, tv1_2.

    python3 scripts/make_versus_map.py [picture.png]
"""
import struct
import sys

SIZE = 640
AT = 512 - SIZE // 2
EDGE = 6

# Walls of one half, in tiles from the square's corner: x, y, width, height.
# All even: the pictures are plates of two by two tiles.
WALLS = [
    # The ring in the middle, open at its four corners and sides.
    (256, 244, 44, 8), (248, 252, 8, 44), (340, 244, 44, 8),
    # A cross of pillars inside it.
    (316, 280, 8, 16),
    # Freq 0's yard, left: three ways out.
    (96, 240, 8, 52), (96, 348, 8, 52), (64, 232, 40, 8), (64, 400, 40, 8),
    (136, 304, 8, 32),
    # The long hall along the top, with four doors to the south.
    (72, 88, 88, 8), (192, 88, 96, 8), (320, 88, 88, 8), (440, 88, 120, 8),
    (232, 40, 8, 24), (400, 32, 8, 24), (552, 56, 8, 40),
    # Rooms between hall and ring.
    (160, 136, 8, 60), (168, 136, 48, 8), (208, 172, 8, 44), (120, 188, 40, 8),
    (300, 128, 8, 56), (308, 176, 56, 8), (356, 128, 8, 28),
    (440, 136, 8, 48), (448, 176, 48, 8), (520, 136, 8, 72), (472, 216, 56, 8),
    (416, 236, 8, 44),
    # Cover in the open.
    (36, 140, 12, 12), (84, 148, 12, 12), (180, 260, 12, 12), (176, 344, 12, 12),
    (216, 304, 8, 32), (268, 204, 12, 12), (412, 200, 12, 12), (588, 100, 12, 12),
    (580, 180, 12, 12), (492, 236, 12, 12), (476, 276, 8, 28), (252, 144, 12, 12),
    (36, 44, 12, 12), (124, 48, 12, 12), (308, 44, 12, 12), (484, 44, 12, 12),
    (56, 320, 8, 8),
]
STARTS = [(36, 304), (112, 116)]

PLATES = [
    (6, 7, 25, 26), (44, 45, 63, 64), (8, 9, 27, 28), (10, 11, 29, 30),
]
FRAME = (18, 19, 37, 38)


def plate(x, y, edge):
    if edge:
        return FRAME
    # Mostly the plain one; which one stands where doesn't change.
    n = (x * 7919 ^ y * 104729) % 23
    return PLATES[0] if n < 14 else PLATES[1] if n < 20 else PLATES[2] if n < 22 else PLATES[3]


def tiles():
    solid = set()

    def block(x, y, w, h):
        assert not (x | y | w | h) & 1, (x, y, w, h)
        for j in range(y, y + h):
            for i in range(x, x + w):
                solid.add((i, j))
                solid.add((SIZE - 1 - i, SIZE - 1 - j))

    for w in WALLS:
        block(*w)
    for i in range(0, SIZE):
        for e in range(EDGE):
            solid |= {(i, e), (i, SIZE - 1 - e), (e, i), (SIZE - 1 - e, i)}
    out = {}
    for x, y in solid:
        edge = min(x, y, SIZE - 1 - x, SIZE - 1 - y) < EDGE
        out[(x + AT, y + AT)] = plate(x // 2, y // 2, edge)[(y & 1) * 2 + (x & 1)]
    return out


def region(name, x, y):
    """One tile, as ASSS packs them (mapdata.c)."""
    def run(kind, n):
        return struct.pack(">H", kind << 13 | n - 1)
    empty, full, rows = 0b001, 0b011, 0b101
    t = b""
    if y:
        t += run(rows, y)
    if x:
        t += run(empty, x)
    t += run(full, 1) + run(empty, 1023 - x) + run(rows, 1023 - y)
    return chunk(b"REGN", chunk(b"rNAM", name.encode()) + chunk(b"rTIL", t))


def chunk(kind, data):
    return kind + struct.pack("<I", len(data)) + data + b"\0" * (-len(data) % 4)


def main():
    at = tiles()
    bmp = bytearray(open("assets/graphics/tiles.bm2", "rb").read())
    bmp += b"\0" * (-len(bmp) % 4)
    body = chunk(b"ATTR", b"NAME=Team versus") + chunk(b"ATTR", b"MAPCREATOR=Subspace Eternal")
    for i, (x, y) in enumerate(STARTS):
        body += region(f"tv0_{i + 1}", AT + x, AT + y)
        body += region(f"tv1_{i + 1}", AT + SIZE - 1 - x, AT + SIZE - 1 - y)
    elvl = b"elvl" + struct.pack("<II", 12 + len(body), 0) + body
    struct.pack_into("<I", bmp, 6, len(bmp))
    bmp += elvl
    struct.pack_into("<I", bmp, 2, len(bmp))
    with open("assets/maps/versus.lvl", "wb") as f:
        f.write(bmp)
        for (x, y), t in sorted(at.items(), key=lambda t: (t[0][1], t[0][0])):
            f.write(struct.pack("<I", t << 24 | y << 12 | x))
    if len(sys.argv) > 1:
        from PIL import Image
        im = Image.new("RGB", (SIZE, SIZE))
        for (x, y) in at:
            im.putpixel((x - AT, y - AT), (150, 150, 150))
        for n, c in ((0, (255, 160, 0)), (1, (90, 160, 255))):
            for x, y in STARTS:
                if n:
                    x, y = SIZE - 1 - x, SIZE - 1 - y
                im.paste(c, (x - 3, y - 3, x + 4, y + 4))
        im.save(sys.argv[1])
    print(len(at), "tiles")


main()
