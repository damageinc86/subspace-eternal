"""Writes a `.lvl` with its own tileset and DCME's regions (for
`make_wasp_map.py` and `make_wasp_test_map.py`)."""
import struct


def rtil(area):
    """DCME's and ASSS's run-length coded tiles: rows of 1024."""
    have = set(area)
    out = bytearray()

    def run(kind, n, most):
        while n > 0:
            k = min(n, most)
            if k <= 32:
                out.append(kind << 6 | k - 1)
            else:
                out.extend((kind << 6 | 32 | (k - 1) >> 8, (k - 1) & 255))
            n -= k

    empty = 0
    rows = {}
    for x, y in have:
        rows.setdefault(y, []).append(x)
    for y in range(1024):
        if y not in rows:
            empty += 1
            continue
        run(2, empty, 1024)
        empty = 0
        xs, x = sorted(rows[y]), 0
        i = 0
        while i < len(xs):
            j = i
            while j + 1 < len(xs) and xs[j + 1] == xs[j] + 1:
                j += 1
            run(0, xs[i] - x, 1024)
            run(1, xs[j] - xs[i] + 1, 1024)
            x = xs[j] + 1
            i = j + 1
        run(0, 1024 - x, 1024)
    run(2, empty, 1024)
    return bytes(out)


def chunk(kind, data):
    return kind + struct.pack("<I", len(data)) + data + b"\0" * (-len(data) % 4)


def write(path, name, tiles, regions, tileset="assets/graphics/tiles.bm2"):
    """`tiles`: (x, y, id); `regions`: (name, tiles, colour)."""
    chunks = chunk(b"ATTR", b"NAME=" + name.encode()) + chunk(b"ATTR", b"PROGRAM=make_wasp_map.py")
    for title, area, colour in regions:
        chunks += chunk(b"REGN", chunk(b"rNAM", title.encode()) + chunk(b"rTIL", rtil(area))
                        + chunk(b"rCOL", bytes(colour) + b"\0"))
    elvl = b"elvl" + struct.pack("<II", len(chunks) + 12, 0) + chunks
    bmp = open(tileset, "rb").read()
    bmp += b"\0" * (-len(bmp) % 4)
    head = b"BM" + struct.pack("<II", len(bmp) + len(elvl), len(bmp)) + bmp[10:]
    body = b"".join(struct.pack("<I", x | y << 12 | t << 24) for x, y, t in tiles)
    open(path, "wb").write(head + elvl + body)
