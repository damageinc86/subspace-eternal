#!/usr/bin/env python3
"""Make Killer Wasp's first map (assets/maps/killer-wasp.lvl) and its settings
(assets/ships/killer-wasp.conf). Run from the project's folder.

The map is 160 x 102 tiles around the middle of the arena, mirrored left and
right (docs/mockups/killer-wasp-first-map-open.png). Region names as in the design.
"""
import re

import lvl

# (Rows count from where the border was before the queen's pods: it is at TOP.)
W, TOP = 160, -12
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
build(0, TOP, 79, TOP)
build(0, 89, 79, 89)
build(0, TOP, 0, 89)
# No rooms (owner, 2026-12-30: "a lot of open space to fly and jump from
# platform to platform", as in Killer Queen Black): short platforms in one open
# space, never less than ten tiles apart, staggered from row to row.
for x0, x1, y in (
    (46, 57, 17),  # under station 1
    (72, 79, 11),
    (35, 45, 27),
    (62, 71, 28),
    (2, 17, 38),  # under cargo field 1
    (76, 79, 39),
    (43, 56, 45),  # under field 3
    (6, 17, 52),  # under station 3
    (24, 37, 60),  # under field 5
    (66, 73, 54),
    (47, 56, 61),
    (14, 25, 77),
    (50, 61, 77),
):
    build(x0, y, x1, y)
# The hive: 12 places for cargo with only a back wall each (owner, 2026-12-30),
# and two wide ways out with doors.
build(30, TOP, 30, 21)
build(0, 21, 30, 21)
bays = []
for row in range(3):
    for col in range(4):
        x, y = 5 + col * 6, 3 + row * 6
        build(x - 1, y, x + 2, y)
        bays.append((x, y + 1))
for x, y in rect(30, 5, 30, 16):
    gap(x, y, x, y)
    for t in both(x, y):
        door[t] = 162
for x, y in rect(9, 21, 20, 21):
    gap(x, y, x, y)
    for t in both(x, y):
        door[t] = 166

tiles = []
for x, y in sorted(wall, key=lambda t: (t[1], t[0])):
    across = (x - 1, y) in wall or (x + 1, y) in wall
    down = (x, y - 1) in wall or (x, y + 1) in wall
    tiles.append((x, y, 114 if across == down else 116 if across else 101))
tiles += [(x, y, t) for (x, y), t in door.items()]

regions = []


def region(name, area, colour):
    regions.append((name, sorted({(x + OX, y + OY) for x, y in area}, key=lambda t: (t[1], t[0])), colour))


def mirrored(area):
    return [(W - 1 - x, y) for x, y in area]


ORANGE, BLUE, GOLD, GREY = (255, 110, 0), (70, 205, 255), (235, 205, 90), (170, 190, 200)
region("freighter track", rect(8, 69, 151, 69), (120, 128, 150))
region("freq0 finish line", rect(7, 63, 7, 75), ORANGE)
region("freq1 finish line", rect(152, 63, 152, 75), BLUE)
region("freq0 base", rect(1, TOP + 1, 29, 20), ORANGE)
region("freq1 base", mirrored(rect(1, TOP + 1, 29, 20)), BLUE)
# Three pods hang from the border over each hive (owner, 2026-12-30): the queen
# comes back out of one. 5 x 6 tiles.
for n, x in enumerate((23, 13, 3), 1):
    pod = rect(x, TOP + 1, x + 4, TOP + 6)
    region(f"freq0 queen pod {n}", pod, ORANGE)
    region(f"freq1 queen pod {n}", mirrored(pod), BLUE)
for n, (x, y) in enumerate(bays, 1):
    region(f"freq0_cb_{n:02}", rect(x, y, x + 1, y + 1), ORANGE)
    region(f"freq1_cb_{n:02}", mirrored(rect(x, y, x + 1, y + 1)), BLUE)
n = 1
for r in ((4, 30, 15, 37), (44, 37, 55, 44), (25, 52, 36, 59), (30, 80, 41, 87)):
    for area in (rect(*r), mirrored(rect(*r))):
        region(f"cargo field {n}", area, GOLD)
        n += 1

# Molasses slows whoever flies through (owner, 2026-12-30, instead of wormholes).
n = 1
for r in ((24, 36, 34, 44), (58, 40, 67, 48)):
    for area in (rect(*r), mirrored(rect(*r))):
        region(f"molasses {n}", area, (96, 56, 24))
        n += 1


def station(n, x, y, left, right):
    region(f"station {n} {left} & {right}", rect(x - 4, y - 2, x + 3, y + 1), GREY)


station(1, 52, 12, "speed", "shield")
station(2, 108, 12, "shield", "speed")
station(3, 12, 47, "laser", "mace")
station(4, 148, 47, "mace", "laser")
station(5, 80, 83, "sword", "laser")


lvl.write("assets/maps/killer-wasp.lvl", "Killer Wasp", [(x + OX, y + OY, t) for x, y, t in tiles], regions)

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
# (MaximumSpeed is what the speed upgrade gives; 2.5% more since 2026-12-30.)
SHIPS = ["Warbird", "Javelin", "Spider", "Leviathan", "Terrier", "Weasel", "Lancaster", "Shark", "Nightwasp"]
for s in SHIPS:
    change(s, Gravity=0, GravityTopSpeed=0, BulletFireEnergy=0, BulletFireDelay=1, InitialEnergy=1000,
           MaximumEnergy=1000, InitialRecharge=4000, MaximumRecharge=4000, InitialGuns=0, MaxGuns=0,
           InitialBombs=0, MaxBombs=0, MaxMines=0, InitialBounty=0, TurretLimit=0, AttachBounty=0,
           CloakStatus=0, StealthStatus=0, XRadarStatus=0, AntiWarpStatus=0, DamageFactor=0,
           InitialRotation=280, MaximumRotation=280, InitialThrust=18, MaximumThrust=22,
           InitialSpeed=2600, MaximumSpeed=3383, AfterburnerEnergy=9000, Radius=18)
# The worker: small and slow; his afterburner only turns him tighter (owner,
# 2026-12-30), so its thrust is high.
change("Spider", InitialThrust=15, MaximumThrust=26, InitialSpeed=1800, MaximumSpeed=2563, Radius=12)
change("Nightwasp", InitialThrust=22, MaximumThrust=26, InitialSpeed=3100, MaximumSpeed=3900,
       InitialRotation=320, MaximumRotation=320, Radius=14)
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
