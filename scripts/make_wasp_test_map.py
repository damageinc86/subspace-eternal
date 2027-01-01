#!/usr/bin/env python3
"""A second Killer Wasp map, for tests only (not in the game): nothing on it
has the shape or place it has on the first. Round hives, crooked bays, a
freighter track with a long slope, stations one above the other, a river of
molasses.

    python3 scripts/make_wasp_test_map.py <file.lvl>
"""
import math
import sys

import lvl

W, H, OX, OY = 100, 80, 460, 470
every = [(x, y) for x in range(W) for y in range(H)]


def turned(area):
    """The other team's: turned round by half."""
    return [(W - 1 - x, H - 1 - y) for x, y in area]


def rect(x0, y0, x1, y1):
    return [(x, y) for y in range(y0, y1 + 1) for x in range(x0, x1 + 1)]


def far(x, y, cx, cy):
    return math.hypot(x - cx, y - cy)


walls, doors, regions = set(), set(), []


def pair(name, area, colour=(200, 200, 200)):
    """The region for freq 0, and its turned twin for freq 1."""
    regions.append((name.format(0), area, colour))
    regions.append((name.format(1), turned(area), colour))


walls |= {(x, y) for x, y in every if x in (0, W - 1) or y in (0, H - 1)}
hx, hy = 17, 22
ring = {t for t in every if 12.4 <= far(*t, hx, hy) < 13.8}
gate = {(x, y) for x, y in ring if (abs(y - hy) < 5 and x > hx) or (abs(x - hx) < 5 and y > hy)}
walls |= ring - gate | set(turned(ring - gate))
doors |= gate | set(turned(gate))
for r in ((40, 2, 40, 14), (22, 44, 36, 44), (68, 30, 80, 30), (8, 44, 8, 50)):
    walls |= set(rect(*r)) | set(turned(rect(*r)))

track = rect(8, 59, 30, 59) + [(30 + k, 59 - k) for k in range(40)] + rect(69, 20, 91, 20)
regions.append(("Freighter Track", sorted(set(track), key=lambda t: (t[1], t[0])), (120, 128, 150)))
arc = [t for t in every if 7 <= far(*t, 14, 59) < 8.6 and t[0] < 12]
pair("freq{} finish line", arc)
pair("freq{} base", [t for t in every if far(*t, hx, hy) < 12.4])
shapes = [
    [(0, 0), (0, 1), (0, 2), (1, 2)],
    [(1, 0), (0, 1), (1, 1), (2, 1), (1, 2)],
    [(0, 0), (1, 0), (2, 0), (3, 0)],
    [(x, y) for x in range(4) for y in range(4) if (x, y) not in ((1, 1), (2, 1), (1, 2), (2, 2))],
    [(0, 0), (1, 0), (1, 1), (2, 1)],
    [(0, 0)],
]
for n, (shape, at) in enumerate(zip(shapes, ((9, 17), (20, 14), (14, 12), (8, 24), (21, 21), (17, 31))), 1):
    pair("freq{}_cb_" + str(n), [(at[0] + x, at[1] + y) for x, y in shape])
pools = [t for t in every if far(*t, 47, 22) < 6.2]
river = [(x, y) for x, y in every if 2 < x < 40 and abs(y - 66 - 3 * math.sin(x / 5)) < 1.8]
for n, area in enumerate((pools, turned(pools), river, turned(river)), 1):
    regions.append((f"molasses {n}", area, (96, 56, 24)))
fields = [
    [(x, y) for x, y in rect(44, 2, 64, 12) if y - 2 <= (x - 44) // 2],
    [t for t in every if 3 <= far(*t, 33, 51) < 6.3 and t[1] < 52],
]
for n, area in enumerate((fields[0], turned(fields[0]), fields[1], turned(fields[1])), 1):
    regions.append((f"cargo field {n}", area, (235, 205, 90)))


def whole(n, a, one, two):
    regions.append((f"station {n} {one} & {two}", rect(*a), (170, 190, 200)))


def station(n, a, b, one, two):
    regions.append((f"station {n} {one}", rect(*a), (170, 190, 200)))
    regions.append((f"station {n} {two}", rect(*b), (170, 190, 200)))


# Two as one rectangle each, standing and lying; two in halves.
whole(1, (35, 28, 38, 35), "laser", "mace")
station(2, (62, 48, 64, 51), (62, 44, 64, 47), "laser", "mace")
whole(3, (80, 8, 87, 11), "sword", "shield")
station(4, (16, 69, 19, 71), (12, 69, 15, 71), "sword", "shield")

regions = [(n, sorted((x + OX, y + OY) for x, y in a), c) for n, a, c in regions]
tiles = [(x, y, 19) for x, y in walls] + [(x, y, 162) for x, y in doors]
tiles = sorted(((x + OX, y + OY, t) for x, y, t in tiles), key=lambda t: (t[1], t[0]))
lvl.write(sys.argv[1], "Killer Wasp test", tiles, regions)
print(len(tiles), "tiles,", len(regions), "regions")
