#!/usr/bin/env python3
"""Make Killer Wasp's first map (assets/maps/killer-wasp.lvl) and its settings
(assets/ships/killer-wasp.conf). Run from the project's folder.

The map is 160 x 90 tiles around the middle of the arena, mirrored left and
right (docs/mockups/killer-wasp-first-map.png). Region names as in the design.
"""
import re
import struct

W, H = 160, 90
OX, OY = 432, 467
wall, door = set(), {}


def both(x, y):
    return ((x, y), (W - 1 - x, y))


def rect(x0, y0, x1, y1):
    return [(x, y) for y in range(y0, y1 + 1) for x in range(x0, x1 + 1)]


def build(*r):
    for t in rect(*r):
        wall.update(both(*t))


def gap(*r):
    for t in rect(*r):
        wall.difference_update(both(*t))


# The border.
build(0, 0, 79, 0)
build(0, 89, 79, 89)
build(0, 0, 0, 89)
# Shelves: long walls whose gaps never line up.
for y, gaps in (
    (26, ((36, 40), (60, 64))),
    (38, ((10, 14), (48, 52))),
    (50, ((28, 32), (62, 66))),
    (62, ((12, 16), (50, 54))),
    (76, ((24, 28), (60, 64))),
):
    build(0, y, 71, y)
    for a, b in gaps:
        gap(a, y, b, y)
build(66, 76, 79, 76)
# The shaft in the middle.
build(71, 26, 71, 62)
gap(71, 30, 71, 34)
gap(71, 53, 71, 58)
# Half walls.
for r in ((24, 33, 24, 38), (44, 26, 44, 32), (42, 44, 42, 50), (20, 38, 20, 44),
          (40, 56, 40, 62), (64, 38, 64, 43), (44, 76, 44, 82), (14, 82, 14, 89)):
    build(*r)
build(48, 8, 56, 8)
build(48, 16, 56, 16)
# The hive: a comb of 12 pockets, two ways out with doors.
build(30, 0, 30, 21)
build(0, 21, 30, 21)
bays = []
for row in range(3):
    for col in range(4):
        x, y = 5 + col * 6, 3 + row * 6
        build(x - 1, y, x - 1, y + 2)
        build(x + 2, y, x + 2, y + 2)
        build(x - 1, y, x + 2, y)
        bays.append((x, y + 1))
for x, y in rect(30, 8, 30, 12):
    gap(x, y, x, y)
    for t in both(x, y):
        door[t] = 162
for x, y in rect(13, 21, 17, 21):
    gap(x, y, x, y)
    for t in both(x, y):
        door[t] = 166
pits = [both(61, 56), both(30, 44)]

tiles = []
for x, y in sorted(wall, key=lambda t: (t[1], t[0])):
    across = (x - 1, y) in wall or (x + 1, y) in wall
    down = (x, y - 1) in wall or (x, y + 1) in wall
    tiles.append((x, y, 114 if across == down else 116 if across else 101))
tiles += [(x, y, t) for (x, y), t in door.items()]
# A wormhole's record is its upper left corner, two tiles from its middle.
tiles += [(x - 2, y - 2, 220) for pair in pits for x, y in pair]
body = b"".join(struct.pack("<I", (x + OX) | (y + OY) << 12 | t << 24) for x, y, t in tiles)

regions = []


def region(name, area, colour):
    regions.append((name, sorted({(x + OX, y + OY) for x, y in area}, key=lambda t: (t[1], t[0])), colour))


def mirrored(area):
    return [(W - 1 - x, y) for x, y in area]


ORANGE, BLUE, GOLD, GREY = (255, 110, 0), (70, 205, 255), (235, 205, 90), (170, 190, 200)
region("freighter track", rect(8, 69, 151, 69), (120, 128, 150))
region("freq0 finish line", rect(7, 63, 7, 75), ORANGE)
region("freq1 finish line", rect(152, 63, 152, 75), BLUE)
region("freq0 base", rect(1, 1, 29, 20), ORANGE)
region("freq1 base", mirrored(rect(1, 1, 29, 20)), BLUE)
for n, (x, y) in enumerate(bays, 1):
    region(f"freq0_cb_{n:02}", rect(x, y, x + 1, y + 1), ORANGE)
    region(f"freq1_cb_{n:02}", mirrored(rect(x, y, x + 1, y + 1)), BLUE)
n = 1
for r in ((3, 28, 14, 35), (49, 41, 60, 48), (20, 53, 31, 60), (30, 79, 41, 86)):
    for area in (rect(*r), mirrored(rect(*r))):
        region(f"cargo field {n}", area, GOLD)
        n += 1


def station(n, x, y, left, right):
    region(f"station {n} {left}", rect(x - 4, y - 1, x - 1, y + 1), GREY)
    region(f"station {n} {right}", rect(x, y - 1, x + 3, y + 1), GREY)


station(1, 52, 12, "speed", "shield")
station(2, 108, 12, "shield", "speed")
station(3, 12, 45, "laser", "mace")
station(4, 148, 45, "mace", "laser")
station(5, 80, 83, "sword", "laser")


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


chunks = chunk(b"ATTR", b"NAME=Killer Wasp") + chunk(b"ATTR", b"PROGRAM=make_wasp_map.py")
for name, area, colour in regions:
    chunks += chunk(b"REGN", chunk(b"rNAM", name.encode()) + chunk(b"rTIL", rtil(area))
                    + chunk(b"rCOL", bytes(colour) + b"\0"))
elvl = b"elvl" + struct.pack("<II", len(chunks) + 12, 0) + chunks
bmp = open("assets/graphics/tiles.bm2", "rb").read()
bmp += b"\0" * (-len(bmp) % 4)
head = b"BM" + struct.pack("<II", len(bmp) + len(elvl), len(bmp)) + bmp[10:]
open("assets/maps/killer-wasp.lvl", "wb").write(head + elvl + body)

# The settings: SVS, with ships that go with the roles.
conf = open("assets/ships/svs.conf", encoding="latin-1").read().replace("\r\n", "\n")
sections = {m[1]: m[2] for m in re.finditer(r"^\[(\w+)\]\n(.*?)(?=^\[|\Z)", conf, re.S | re.M)}


def change(name, **keys):
    text = sections[name]
    for k, v in keys.items():
        k = k.replace("_", "-")
        text, n = re.subn(rf"^{k}=.*$", f"{k}={v}", text, flags=re.M)
        if not n:
            text = text.rstrip("\n") + f"\n{k}={v}\n\n"
    sections[name] = text


sections["Nightwasp"] = sections["Spider"]
SHIPS = ["Warbird", "Javelin", "Spider", "Leviathan", "Terrier", "Weasel", "Lancaster", "Shark", "Nightwasp"]
for s in SHIPS:
    change(s, Gravity=0, GravityTopSpeed=0, BulletFireEnergy=0, BulletFireDelay=1, InitialEnergy=1000,
           MaximumEnergy=1000, InitialRecharge=4000, MaximumRecharge=4000, InitialGuns=0, MaxGuns=0,
           InitialBombs=0, MaxBombs=0, MaxMines=0, InitialBounty=0, TurretLimit=0, AttachBounty=0,
           CloakStatus=0, StealthStatus=0, XRadarStatus=0, AntiWarpStatus=0, DamageFactor=0,
           InitialRotation=280, MaximumRotation=280, InitialThrust=18, MaximumThrust=22,
           InitialSpeed=2600, MaximumSpeed=3300, AfterburnerEnergy=9000, Radius=18)
# The worker: small and slow; pits pull it.
change("Spider", Gravity=60, InitialThrust=15, MaximumThrust=19, InitialSpeed=1800, MaximumSpeed=2500, Radius=12)
change("Nightwasp", InitialThrust=22, MaximumThrust=26, InitialSpeed=3100, MaximumSpeed=3900,
       InitialRotation=320, MaximumRotation=320, Radius=14)
change("Lancaster", InitialGuns=1, MaxGuns=1, BulletSpeed=6000)
change("Bullet", BulletDamageLevel=5000, BulletDamageUpgrade=0, BulletAliveTime=250, ExactDamage=1)
change("Prize", PrizeFactor=0, PrizeMinExist=0, PrizeMaxExist=1, DeathPrizeTime=0)
change("Flag", MaxFlags=0, CarryFlags=0, EnterGameFlaggingDelay=0)
change("Team", MaxFrequency=2, MaxPerTeam=5, MaxPerPrivateTeam=5, DesiredTeams=2)
change("Kill", EnterDelay=248, FixedKillReward=100, BountyIncreaseForKill=0)
change("Door", DoorDelay=400, DoorMode=0)
change("Misc", ShipCount=9, BounceFactor=28)
change("Spawn", Team0_X=OX + 15, Team0_Y=OY + 8, Team0_Radius=2, Team1_X=OX + 144, Team1_Y=OY + 8, Team1_Radius=2)
sections["PrizeWeight"] = re.sub(r"=\d+", "=0", sections["PrizeWeight"])
order = ["PrizeWeight"] + SHIPS + [s for s in sections if s not in SHIPS + ["PrizeWeight"]]
with open("assets/ships/killer-wasp.conf", "w", encoding="latin-1", newline="\r\n") as f:
    f.write("; Killer Wasp: Nightwasp is the queen, Spider the worker, Lancaster the laser,\n"
            "; Javelin the mace, Warbird the sword.\n")
    for s in order:
        f.write(f"[{s}]\n{sections[s].strip(chr(10))}\n\n")
print(len(tiles), "tiles,", len(regions), "regions")
