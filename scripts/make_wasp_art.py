#!/usr/bin/env python3
"""Makes Killer Wasp's placeholder pictures (original, computed here): the
freighter, its docks, the upgrade stations, the nuggets, and the pieces that
bays, finish lines, molasses and cargo fields of any shape are laid with. Each is a relief of metal lit
from the top left, as the pre-rendered pictures of the nineties were.

    python3 scripts/make_wasp_art.py [folder for a preview]

`*-lights.png` hold only what glows, white: the game colours it.
"""
import os
import sys

import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage as nd

S = 6  # drawn this much larger
OUT = os.path.join(os.path.dirname(__file__), "..", "assets", "wasp")
rng = np.random.default_rng(11)

STEEL, DARK, DEEP = (128, 136, 152), (74, 80, 94), (34, 38, 48)


class Relief:
    def __init__(self, w, h, repeats=0):
        """`repeats`: its dirt comes again after so many pixels."""
        self.w, self.h, self.repeats = w, h, repeats
        n = (h * S, w * S)
        self.high = np.zeros(n)
        self.colour = np.zeros(n + (3,))
        self.solid = np.zeros(n, bool)
        self.gloss = np.zeros(n)
        self.glow = np.zeros(n)

    def mask(self, draw):
        im = Image.new("L", (self.w * S, self.h * S))
        draw(ImageDraw.Draw(im))
        return np.asarray(im) > 0

    def poly(self, points):
        return self.mask(lambda d: d.polygon([(x * S, y * S) for x, y in points], fill=255))

    def rect(self, x0, y0, x1, y1, r=0):
        box = (x0 * S, y0 * S, x1 * S - 1, y1 * S - 1)
        return self.mask(lambda d: d.rounded_rectangle(box, r * S, fill=255))

    def disc(self, x, y, r):
        return self.mask(lambda d: d.ellipse(((x - r) * S, (y - r) * S, (x + r) * S, (y + r) * S), fill=255))

    def raise_(self, m, high, colour=None, bevel=1.5, gloss=0.35, base=None):
        """Put a block of metal on what is there (or sink one: high < 0)."""
        edge = np.clip(nd.distance_transform_edt(m) / (bevel * S), 0, 1)
        floor = self.high if base is None else np.full_like(self.high, base)
        self.high = np.where(m, floor + high * edge, self.high)
        if colour is not None:
            self.colour[m] = colour
        self.gloss = np.where(m, gloss, self.gloss)
        self.solid |= m

    def dome(self, x, y, r, high, colour=None, m=None, gloss=0.8):
        yy, xx = np.mgrid[0 : self.h * S, 0 : self.w * S] / S
        d = ((xx - x) ** 2 + (yy - y) ** 2) / r**2
        inside = (d < 1) & (True if m is None else m)
        self.high = np.where(inside, self.high + high * np.sqrt(np.clip(1 - d, 0, 1)), self.high)
        if colour is not None:
            self.colour[inside] = colour
        self.gloss = np.where(inside, gloss, self.gloss)
        self.solid |= inside

    def paint(self, m, colour, share=1.0):
        self.colour[m] = self.colour[m] * (1 - share) + np.array(colour) * share

    def light(self, m, share=1.0):
        self.glow = np.maximum(self.glow, m * share)

    def seam(self, m):
        """A groove round an area."""
        edge = m ^ nd.binary_erosion(m, iterations=int(0.7 * S))
        self.high = np.where(edge, self.high - 0.8, self.high)
        self.colour[edge] *= 0.6

    def rivets(self, points):
        for x, y in points:
            self.dome(x, y, 0.9, 0.8)

    def picture(self):
        high = nd.gaussian_filter(self.high, S * 0.22) * S
        gy, gx = np.gradient(high)
        up = 1.0 / np.sqrt(gx**2 + gy**2 + 1)
        n = np.stack([-gx * up, -gy * up, up], -1)
        sun = np.array([-0.52, -0.62, 0.78])
        sun /= np.linalg.norm(sun)
        lit = np.clip(n @ sun, 0, 1)
        half = sun + np.array([0, 0, 1])
        half /= np.linalg.norm(half)
        shine = np.clip(n @ half, 0, 1) ** 28 * self.gloss
        # Shade in the corners, and a short shadow to the lower right.
        near = nd.gaussian_filter(self.high, S * 2.2)
        corner = np.clip(1 - (near - self.high) * 0.085, 0.45, 1.08)
        shadow = np.zeros_like(self.high)
        for k in range(1, 9):
            step = int(k * S * 0.55)
            moved = nd.shift(self.high, (step, step), order=0)
            shadow = np.maximum(shadow, np.clip(moved - self.high - k * 0.55, 0, 1.2) / 1.2)
        n = self.repeats * S
        noise = np.random.default_rng(5) if n else rng
        size = (n, n) if n else self.high.shape
        mode = "wrap" if n else "reflect"
        dirt = nd.gaussian_filter(noise.normal(size=size), S * 1.6, mode=mode)
        dirt = 1 + (0.035 if n else 0.07) * dirt / dirt.std()
        grain = 1 + 0.03 * nd.gaussian_filter1d(noise.normal(size=size), S * 2, axis=1, mode=mode) * 3
        if n:
            times = (self.h // self.repeats, self.w // self.repeats)
            dirt, grain = np.tile(dirt, times), np.tile(grain, times)
        light = (0.22 + 0.98 * lit) * corner * (1 - 0.5 * nd.gaussian_filter(shadow, S * 0.4))
        rgb = self.colour * (light * dirt * grain)[..., None] + 255 * shine[..., None]
        a = self.solid.astype(float)
        return self.small(rgb, a)

    def small(self, rgb, a):
        shape = (self.h, S, self.w, S)
        alpha = a.reshape(shape).mean((1, 3))
        c = (np.clip(rgb, 0, 255) * a[..., None]).reshape(shape + (3,)).mean((1, 3))
        c = c / np.maximum(alpha, 1e-6)[..., None]
        out = np.dstack([c, alpha * 255])
        return Image.fromarray(np.clip(out, 0, 255).astype("uint8"), "RGBA")

    def lights(self):
        soft = np.clip(self.glow + 0.55 * nd.gaussian_filter(self.glow, S * 1.6), 0, 1)
        return self.small(np.full(self.colour.shape, 255.0), soft)


def both(m, axis):
    return m | np.flip(m, axis)


def freighter():
    """224 x 80 in a picture of 240 x 92, bow to the right and to the left."""
    w, h = 240, 92
    f = Relief(w, h)
    cx, cy = w / 2, h / 2

    def sym(points):
        """Mirrored to both ends and both sides."""
        m = f.poly([(cx + x, cy + y) for x, y in points])
        return both(both(m, 0), 1)

    # Four engine blocks at the corners, under the hull.
    f.raise_(sym([(50, 26), (92, 26), (98, 32), (98, 38), (92, 42), (56, 42), (50, 38)]), 5, DARK, 3, 0.5)
    for i in range(6):
        x = 60 + i * 5.5
        f.raise_(sym([(x, 33), (x + 2.5, 33), (x + 2.5, 43), (x, 43)]), -2, DEEP, 0.6)
    # The hull.
    hull = sym([(0, 0), (112, 0), (112, 13), (100, 25), (88, 33), (46, 33), (42, 37), (0, 37)])
    f.raise_(hull, 7, STEEL, 3.5, 0.4)
    f.seam(sym([(0, 0), (108, 0), (108, 12), (97, 22), (86, 29.5), (0, 29.5)]))
    # The hold, sunk between the walls.
    hold = sym([(0, 0), (84, 0), (84, 26), (0, 26)])
    f.raise_(hold, -4, DEEP, 1.2, 0.1)
    # Containers: two rows of three on each side of the bridge.
    paints = [(150, 74, 48), (72, 104, 122), (158, 128, 62), (96, 112, 84), (124, 128, 136), (134, 62, 56)]
    k = 0
    for side in (-1, 1):
        for i in range(3):
            for row in (-1, 1):
                x0 = cx + (25 + i * 19.6 if side > 0 else -25 - 18 - i * 19.6)
                y0 = cy + (3.2 if row > 0 else -24.2)
                box = f.rect(x0, y0, x0 + 18, y0 + 21, 0.6)
                c = paints[(k * 5 + i) % 6]
                k += 1
                f.raise_(box, 9, c, 1.0, 0.25)
                for j in range(7):
                    x = x0 + 1.9 + j * 2.35
                    f.raise_(f.rect(x, y0 + 2.2, x + 1.0, y0 + 18.8), -1.1, None, 0.5, 0.15)
                f.paint(f.rect(x0 + 5, y0 + 8.4, x0 + 13, y0 + 12.4), (205, 200, 186), 0.45)
                f.rivets([(x0 + a, y0 + b) for a in (1.2, 16.8) for b in (1.2, 19.8)])
    # Pipes along the spine.
    for y in (-1.2, 1.2):
        f.raise_(f.rect(cx - 86, cy + y - 0.9, cx + 86, cy + y + 0.9, 0.9), 3, (150, 132, 96), 0.9, 0.7)
    # The bridge across the middle.
    f.raise_(f.rect(cx - 20, cy - 31, cx + 20, cy + 31, 4), 8, (146, 152, 166), 2.4, 0.5)
    f.raise_(f.rect(cx - 13, cy - 24, cx + 13, cy + 24, 5), 5, (112, 120, 138), 2.4, 0.5)
    f.raise_(f.rect(cx - 8, cy - 11, cx + 8, cy + 11, 5), 4, (164, 170, 182), 3, 0.7)
    f.dome(cx, cy, 4.6, 3.4, (92, 100, 116))
    for y in (-20, -16.5, 13.7, 17.2):
        glass = f.rect(cx - 9.5, cy + y, cx + 9.5, cy + y + 2.3, 0.6)
        f.raise_(glass, -1.2, (26, 30, 40), 0.5, 0.9)
        for i in range(6):
            f.light(f.rect(cx - 8.6 + i * 3.0, cy + y + 0.4, cx - 6.6 + i * 3.0, cy + y + 1.9))
    f.seam(f.rect(cx - 17, cy - 28, cx + 17, cy + 28, 3))
    # The ends: a collar for the dock, striped as a warning.
    for side in (-1, 1):
        def end(a, b, y, r=0):
            x0, x1 = sorted((cx + side * a, cx + side * b))
            return f.rect(x0, cy - y, x1, cy + y, r)

        f.raise_(end(87, 104, 17, 2), 4, DARK, 1.6, 0.4)
        yy, xx = np.mgrid[0 : h * S, 0 : w * S] / S
        bars = ((xx * side + np.abs(yy - cy)) % 7) < 3.5
        f.paint(end(89, 95, 15.4, 1) & bars, (214, 168, 40), 0.9)
        f.paint(end(89, 95, 15.4, 1) & ~bars, (26, 26, 28), 0.85)
        f.raise_(end(100, 118, 9, 2), 6, (104, 112, 128), 1.8, 0.6)
        f.raise_(end(106, 114, 5.5, 1), -3, DEEP, 1)
    lamps = sym([(98.6, 17.6), (102.2, 14.0), (104.0, 15.8), (100.4, 19.4)])
    f.raise_(lamps, 1.6, (190, 194, 200), 0.8, 0.9)
    f.light(lamps)
    # Handrails, hatches, rivets.
    for sx in (-1, 1):
        for sy in (-1, 1):
            f.raise_(f.disc(cx + sx * 74, cy + sy * 29.7, 2.6), 1.6, (150, 156, 168), 1, 0.6)
            f.rivets([(cx + sx * x, cy + sy * 31.4) for x in range(28, 70, 6)])
            f.raise_(f.rect(cx + sx * 38 - 5, cy + sy * 34.6 - 1.4, cx + sx * 38 + 5, cy + sy * 34.6 + 1.4, 1), 2, DARK, 0.8)
    return {"freighter": f.picture(), "freighter-lights": f.lights()}


def dock():
    """A cradle of 72 x 72 that opens to the right, away from the hull."""
    d = Relief(72, 72)
    c = 36
    yy, xx = np.mgrid[0 : 72 * S, 0 : 72 * S] / S
    r = np.hypot(xx - c, yy - c)
    a = np.degrees(np.arctan2(yy - c, xx - c))
    d.raise_((r < 24.5), 1, (30, 33, 42), 1, 0.1)
    for k in (8, 15):
        d.high = np.where(np.abs(r - k) < 0.7, d.high - 0.8, d.high)
    # Two jaws round the back.
    jaws = (r > 21) & (r < 32) & (np.abs(a) > 42)
    d.raise_(jaws, 8, STEEL, 2.6, 0.5)
    d.raise_((r > 23.6) & (r < 28.6) & (np.abs(a) > 46), -3, DEEP, 0.9, 0.1)
    # The coil lies in the groove.
    for i in range(24):
        mid = 52 + i * (256 / 23)
        off = np.abs((a - mid + 180) % 360 - 180)
        bar = (off < 3.6) & (r > 23.9) & (r < 28.3)
        d.raise_(bar, 2.2, (120, 104, 84), 0.7, 0.7)
        d.light(bar)
    for side in (-1, 1):
        x, y = c + 28.5 * np.cos(np.radians(43)), c + side * 28.5 * np.sin(np.radians(43))
        d.raise_(d.disc(x, y, 5), 3, (150, 156, 170), 2, 0.7)
        d.raise_(d.disc(x, y, 2), -2, DEEP, 0.8)
    d.raise_(d.rect(0, c - 8, 9, c + 8, 2), 8, (104, 112, 128), 2, 0.5)
    return {"dock": d.picture(), "dock-lights": d.lights()}


def station():
    """136 x 64: a chamber that opens up and down between two round screens."""
    w, h = 136, 64
    s = Relief(w, h)
    cx, cy = w / 2, h / 2
    yy, xx = np.mgrid[0 : h * S, 0 : w * S] / S
    r = np.hypot(xx - cx, yy - cy)

    def sym(points):
        return both(both(s.poly([(cx + x, cy + y) for x, y in points]), 0), 1)

    wing = sym([(16, 0), (66, 0), (66, 13), (58, 22), (34, 22), (28, 28), (16, 28)])
    s.raise_(wing, 5, STEEL, 2.6, 0.45)
    s.seam(sym([(26, 0), (63, 0), (63, 12), (57, 19), (30, 19), (26, 23)]))
    # The chamber's floor, and the way in from both sides.
    ramp = sym([(0, 0), (15, 0), (15, 29), (0, 29)])
    s.raise_(ramp, 1.5, (52, 57, 70), 1, 0.2, base=0)
    for y in (21, 24.5):
        for sy in (-1, 1):
            chevron = (np.abs((yy - cy) * sy - y - np.abs(xx - cx) * 0.35) < 0.8) & (np.abs(xx - cx) < 9)
            s.light(chevron & ((yy - cy) * sy > 0), 0.9)
    s.raise_(r < 23, 1, (40, 44, 56), 1, 0.2, base=0)
    for k in (7, 13, 18.5):
        s.high = np.where(np.abs(r - k) < 0.6, s.high - 0.7, s.high)
    for k in range(8):
        a = np.radians(k * 45 + 22.5)
        off = np.abs((xx - cx) * np.sin(a) - (yy - cy) * np.cos(a))
        ahead = (xx - cx) * np.cos(a) + (yy - cy) * np.sin(a)
        s.light((off < 0.7) & (ahead > 8) & (ahead < 12), 0.7)
    # The rim, open above and below.
    rim = (r > 22.5) & (r < 29.5) & (np.abs(xx - cx) > 15)
    s.raise_(rim, 9, (142, 149, 164), 2.2, 0.6)
    s.light((np.abs(r - 26) < 0.9) & (np.abs(xx - cx) > 16.5))
    for sx in (-1, 1):
        for sy in (-1, 1):
            s.raise_(s.disc(cx + sx * 17, cy + sy * 20.6, 3.4), 12, (164, 170, 182), 1.6, 0.8, base=2)
        # The screens for the two powers.
        x = cx + sx * 47
        s.raise_(s.disc(x, cy, 17), 4, (120, 127, 143), 1.8, 0.5)
        s.raise_(s.disc(x, cy, 13.6), -5, (14, 17, 26), 1.2, 0.9)
        rr = np.hypot(xx - x, yy - cy)
        s.light(np.abs(rr - 15.3) < 0.7)
        s.rivets([(x + 15.3 * np.cos(t), cy + 15.3 * np.sin(t)) for t in np.radians(range(45, 360, 90))])
    return {"station": s.picture(), "station-lights": s.lights()}


def shell():
    """The left half of the chamber's lid, 28 x 56; the right one mirrors it."""
    s = Relief(28, 56)
    yy, xx = np.mgrid[0 : 56 * S, 0 : 28 * S] / S
    r = np.hypot(xx - 28, yy - 28)
    s.dome(28, 28, 27, 15, (134, 142, 160))
    for k in (11, 18.5):
        s.high = np.where(np.abs(r - k) < 0.8, s.high - 1.2, s.high)
        s.colour[np.abs(r - k) < 0.8] = DEEP
    for a in (-52, 0, 52):
        t = np.radians(180 + a)
        off = np.abs((xx - 28) * np.sin(t) - (yy - 28) * np.cos(t))
        ahead = (xx - 28) * np.cos(t) + (yy - 28) * np.sin(t)
        rib = (off < 1.8) & (ahead > 11) & (r < 25.5)
        s.high = np.where(rib, s.high + 1.6, s.high)
        s.light((off < 0.6) & (ahead > 12.5) & (ahead < 24))
    s.light((xx > 26.6) & (r < 26))
    return {"shell": s.picture(), "shell-lights": s.lights()}


# Areas of any shape. A tile is laid from four quarters of 8 x 8, and each
# quarter looks at its neighbours: the outer corner, an edge above (or below),
# an edge beside, an inner corner, or nothing but more of the same. A sheet has
# these five side by side, 16 x 16 each.
AREA = 7  # tiles drawn around the one that is cut out


def pieces(make):
    out = {}
    for kind in range(5):
        for qx in (0, 1):
            for qy in (0, 1):
                ty, tx = np.mgrid[0 : AREA * 16 * S, 0 : AREA * 16 * S] // (16 * S)
                mid = AREA // 2
                beside = tx < mid if qx == 0 else tx > mid
                above = ty < mid if qy == 0 else ty > mid
                gone = [beside | above, above, beside, beside & above, tx < 0][kind]
                area = Relief(AREA * 16, AREA * 16, 16)
                make(area, ~gone)
                at = (mid * 16 + qx * 8, mid * 16 + qy * 8)
                for name, im in (("", area.picture()), ("-lights", area.lights())):
                    sheet = out.setdefault(name, Image.new("RGBA", (80, 16)))
                    cut = im.crop((at[0], at[1], at[0] + 8, at[1] + 8))
                    sheet.paste(cut, (kind * 16 + qx * 8, qy * 8))
    return out


def rounded(m, r):
    """The area with its outer corners rounded."""
    core = nd.distance_transform_edt(np.pad(m, 1, constant_values=True))[1:-1, 1:-1] > r * S
    return nd.distance_transform_edt(~core) <= r * S


def depth(m):
    return nd.distance_transform_edt(m) / S


def bay(a, m):
    """A cradle for a nugget: a flat steel frame, a line of light, a sunk floor."""
    m = rounded(m, 4)
    d = depth(m)
    a.raise_(m, 3, STEEL, 1.6, 0.5)
    a.raise_(d > 3.4, -3.4, DEEP, 0.8, 0.2)
    a.light((d > 3.7) & (d < 5.1))
    yy, xx = np.mgrid[0 : a.h * S, 0 : a.w * S] / S
    a.high = np.where((d > 5.6) & (((xx % 8) < 0.9) | ((yy % 8) < 0.9)), a.high - 0.7, a.high)
    a.solid = m


def finish(a, m):
    """Floor plates with a lamp in each tile."""
    d = depth(m)
    yy, xx = np.mgrid[0 : a.h * S, 0 : a.w * S] / S
    a.raise_(m, 2.6, DARK, 1.6, 0.4)
    tile = np.maximum(np.abs(xx % 16 - 8), np.abs(yy % 16 - 8))
    a.high = np.where(m & (tile > 7.3), a.high - 1.1, a.high)
    a.raise_(m & (tile < 5.4), -1.3, (52, 57, 70), 0.8, 0.8)
    a.light(m & (tile < 4.4), 0.8)
    a.light((d > 1.0) & (d < 2.0))


def field(a, m):
    """Only a broken line of light round it."""
    d = depth(m)
    yy, xx = np.mgrid[0 : a.h * S, 0 : a.w * S] / S
    a.light((d > 1.2) & (d < 2.3) & (((xx + yy) % 8) < 4.5))


def puffs():
    """Four wisps of fog, 128 x 128 each: only thicker and thinner, with no
    light or shadow (that looked like floating skulls). White; the game
    colours them."""
    g = np.random.default_rng(12)
    out = Image.new("RGBA", (512, 128))
    yy, xx = np.mgrid[0:128, 0:128] - 63.5
    for i in range(4):
        # Long soft streaks, slightly aslant.
        n = sum(nd.gaussian_filter(g.normal(size=(128, 128)), (w, w * 2.2), mode="wrap") * w for w in (7, 12))
        n = nd.rotate(np.tile(n / n.std(), (2, 2)), 14 * (i - 1.5), reshape=False, mode="wrap")[64:192, 64:192]
        r = np.hypot(xx, yy) / 62
        body = np.cos(np.clip(r, 0, 1) * np.pi / 2) ** 2
        thick = np.clip(body * (0.72 + 0.17 * n), 0, 1)
        white = np.full((128, 128, 3), 255.0)
        out.paste(Image.fromarray(np.dstack([white, thick * 255]).astype("uint8"), "RGBA"), (i * 128, 0))
    return out


def nugget():
    """A lump of gold with flat faces, turning. The size and the rows are the
    original powerball's (`powerb.bm2`): 10 pictures of 16 x 16; then dimmer,
    for one just thrown; then the sparks that it leaves behind."""
    g = np.random.default_rng(21)
    faces = []
    for ring, slope, far in ((5, 0.55, 4.0), (7, 1.35, 5.8), (8, 3.6, 6.8)):
        for k in range(ring):
            a = (k + g.uniform(-0.28, 0.28)) * 2 * np.pi / ring + slope
            faces.append((a, slope * g.uniform(0.85, 1.15), far * g.uniform(0.93, 1.05)))
    out = Image.new("RGBA", (160, 48))
    for i in range(10):
        n = Relief(16, 16)
        yy, xx = np.mgrid[0 : 16 * S, 0 : 16 * S] / S - 8
        high = np.full(xx.shape, 4.4)
        for a, slope, far in faces:
            t = a + i * np.pi / 5
            high = np.minimum(high, (far - xx * np.cos(t) - yy * np.sin(t)) * slope + (0 if slope > 1 else 2.0))
        m = high > 0
        n.high = np.where(m, high, 0)
        n.colour[m] = (240, 172, 44)
        n.gloss = np.where(m, 1.6, 0)
        n.solid = m
        im = n.picture()
        out.paste(im, (i * 16, 0))
        dim = np.asarray(im).astype(float)
        dim[..., :3] *= (0.66, 0.55, 0.5)
        out.paste(Image.fromarray(dim.astype(np.uint8)), (i * 16, 16))
    # Sparks: they drift apart and go out one by one.
    for _ in range(34):
        a, r, life = g.uniform(0, 2 * np.pi), abs(g.normal(0, 3.2)), g.uniform(2, 10)
        for i in range(10):
            left = 1 - i / life
            if left > 0:
                far = min(r + i * 0.22, 7.4)
                x, y = int(8 + far * np.cos(a)), int(8 + far * np.sin(a))
                out.putpixel((i * 16 + x, 32 + y), (255, int(110 + 110 * left), int(30 + 60 * left), int(60 + 170 * left)))
    return out


def rail():
    """16 pixels of the freighter's track, to the right."""
    t = Relief(48, 24, 0)
    for x in (0, 16, 32):
        t.raise_(t.rect(x + 5, 3, x + 11, 21, 1), 1.6, (50, 55, 68), 1.0, 0.25)
    for y in (6.5, 17.5):
        t.raise_(t.rect(0, y - 1.3, 48, y + 1.3), 2.4, (112, 120, 136), 1.0, 0.7)
    for x in (0, 16, 32):
        t.light(t.rect(x + 7, 11, x + 9, 13))
    cut = lambda im: im.crop((16, 0, 32, 24))
    return {"rail": cut(t.picture()), "rail-lights": cut(t.lights())}


def mace():
    """The mace's head, 28 x 28, its chain to the left; and a link of it."""
    m = Relief(28, 28)
    c = 14
    yy, xx = np.mgrid[0 : 28 * S, 0 : 28 * S] / S
    # Eight spikes, every other one longer, and the socket of the chain.
    for i in range(8):
        a = np.radians(i * 45 + 22.5)
        far = 12.8 if i % 2 else 11.6
        ux, uy = np.cos(a), np.sin(a)
        spike = m.poly([(c + ux * 4 - uy * 3.9, c + uy * 4 + ux * 3.9), (c + ux * far, c + uy * far),
                        (c + ux * 4 + uy * 3.9, c + uy * 4 - ux * 3.9)])
        m.raise_(spike, 4.5, (176, 184, 200), 1.6, 0.9)
    m.raise_(m.rect(1.5, c - 2, 8, c + 2, 1), 4, DARK, 1.2, 0.5)
    m.dome(c, c, 7.4, 8, (118, 126, 146), gloss=0.9)
    # A glowing seam round it, and a stud in the middle.
    r = np.hypot(xx - c, yy - c)
    m.high = np.where(np.abs(r - 4.9) < 0.7, m.high - 1.2, m.high)
    m.light(np.abs(r - 4.9) < 0.6)
    m.dome(c, c, 2.2, 1.8, (196, 202, 214), gloss=1.2)
    k = Relief(8, 6)
    ky, kx = np.mgrid[0 : 6 * S, 0 : 8 * S] / S
    o = ((kx - 4) / 3.7) ** 2 + ((ky - 3) / 2.6) ** 2
    k.raise_((o < 1) & (o > 0.24), 2.4, (150, 158, 174), 0.8, 0.8)
    return {"mace": m.picture(), "mace-lights": m.lights(), "link": k.picture()}


# The queen's pod (owner, 2026-12-30; third design: "closer to our established
# graphics theme"): made of what freighter, dock and station are made of, seen
# from above as they are. Its chamber's middle:
POD = (40, 56)
# Its coil has this many pieces a side; each is lit by the game on its own.
COIL = 11


def pod():
    """80 x 104: a block of hull at the wall, and a round chamber that opens
    away from it."""
    w, h = 80, 104
    p = Relief(w, h)
    cx, cy = POD
    yy, xx = np.mgrid[0 : h * S, 0 : w * S] / S
    r = np.hypot(xx - cx, yy - cy)

    def sym(points):
        return both(p.poly([(cx + x, y) for x, y in points]), 1)

    # Finned blocks at both sides, under the hull, as the freighter's engines.
    p.raise_(sym([(24, 18), (35, 18), (39, 22), (39, 38), (35, 43), (24, 43)]), 5, DARK, 2.6, 0.5)
    for k in range(4):
        y = 21 + k * 5
        p.raise_(sym([(31, y), (40, y), (40, y + 2.4), (31, y + 2.4)]), -2, DEEP, 0.6)
    # The hull at the wall, and its neck down to the chamber.
    p.raise_(sym([(0, 0), (40, 0), (40, 15), (32, 23), (27, 28), (27, 50), (0, 50)]), 7, STEEL, 3, 0.45)
    p.seam(sym([(0, 3), (36.5, 3), (36.5, 13.5), (29.5, 21), (0, 21)]))
    p.rivets([(cx + k * x, 18) for x in (20, 25) for k in (-1, 1)] + [(cx + k * 34, 6) for k in (-1, 1)])
    # A plain dark bar (owner: instead of the freighter's stripes), and lamps.
    p.raise_(p.rect(cx - 18, 6, cx + 18, 13, 1.2), 3, (62, 67, 79), 1.4, 0.5)
    for side in (-1, 1):
        for y in (6.0, 10.0):
            x = cx + side * 27
            p.raise_(p.rect(x - 4.5, y - 0.6, x + 4.5, y + 2.6, 0.5), -1.2, (26, 30, 40), 0.5, 0.9)
            for i in range(3):
                p.light(p.rect(x - 4 + i * 2.9, y, x - 2 + i * 2.9, y + 2))
        # Brass pipes feed the chamber.
        for x in (8, 12.5):
            pipe = p.rect(cx + side * x - 1.5, 15, cx + side * x + 1.5, 32, 1.4)
            p.raise_(pipe, 3.4, (156, 136, 98), 1.4, 0.8)
    # The slab the chamber stands on, and the way out.
    p.raise_(sym([(x, cy + y) for x, y in ((0, -32), (22, -32), (38, -16), (38, 16), (29, 30), (24, 38), (0, 38))]), 5, STEEL, 2.8, 0.45, base=2)
    p.seam(sym([(x, cy + y) for x, y in ((0, -28), (21, -28), (35, -14), (35, 15), (27, 27), (0, 27))]))
    ramp = p.rect(cx - 15, cy, cx + 15, cy + 44, 1)
    p.raise_(ramp, 1.5, (52, 57, 70), 1, 0.2, base=0)
    for y in (cy + 28, cy + 33, cy + 38):
        chevron = (np.abs(yy - y + np.abs(xx - cx) * 0.35) < 0.9) & (np.abs(xx - cx) < 10)
        p.light(chevron, 0.95)
    # The well, with the station's rings.
    p.raise_(r < 25, 1, (40, 44, 56), 1, 0.2, base=0)
    for k in (8, 14, 20):
        p.high = np.where(np.abs(r - k) < 0.6, p.high - 0.7, p.high)
    for k in range(8):
        a = np.radians(k * 45 + 22.5)
        off = np.abs((xx - cx) * np.sin(a) - (yy - cy) * np.cos(a))
        ahead = (xx - cx) * np.cos(a) + (yy - cy) * np.sin(a)
        p.light((off < 0.7) & (ahead > 9) & (ahead < 13), 0.7)
    # The rim, open below, with the dock's groove for the coil.
    gap = (yy > cy) & (np.abs(xx - cx) < 15)
    rim = (r > 24.5) & (r < 35) & ~gap
    p.raise_(rim, 9, (142, 149, 164), 2.4, 0.6)
    p.raise_((r > 27) & (r < 32) & ~gap & (np.abs(xx - cx) > 2.5), -3, DEEP, 0.9, 0.1)
    for bar in coil(xx, yy):
        p.raise_(bar, 2.2, (120, 104, 84), 0.7, 0.7)
    for side in (-1, 1):
        x, y = cx + side * 17.2, cy + 24.6
        p.raise_(p.disc(x, y, 4.4), 12, (164, 170, 182), 1.8, 0.8, base=2)
        p.raise_(p.disc(x, y, 1.7), -2, DEEP, 0.8)
    return {"pod": p.picture(), "pod-lights": p.lights()}


def coil(xx, yy):
    """The coil's pieces, from the way out up both sides, two by two."""
    cx, cy = POD
    r = np.hypot(xx - cx, yy - cy)
    a = np.degrees(np.arctan2(np.abs(xx - cx), yy - cy))  # 0: down, 180: up
    for i in range(COIL):
        yield (np.abs(a - (40 + i * 13)) < 4.4) & (r > 27.3) & (r < 31.7)


def pod_coil():
    """The coil's light, a column of 80 x 80 pictures: 0 to all pieces lit."""
    sheet = Image.new("RGBA", (80, 80 * (COIL + 1)))
    yy, xx = np.mgrid[0 : 80 * S, 0 : 80 * S] / S
    yy = yy + POD[1] - 40
    for n in range(1, COIL + 1):
        p = Relief(80, 80)
        for i, bar in enumerate(coil(xx, yy)):
            if i < n:
                p.light(bar)
        sheet.paste(p.lights(), (0, 80 * n))
    return {"pod-coil": sheet}


def pod_lid():
    """The left half of the dome over the chamber, 26 x 52, with half a round
    window in it; the right one mirrors it. As the station's `shell`."""
    s = Relief(26, 52)
    c = 26
    yy, xx = np.mgrid[0 : 52 * S, 0 : 26 * S] / S
    r = np.hypot(xx - c, yy - c)
    s.dome(c, c, 25.4, 14, (134, 142, 160), m=r > 11.5)
    s.raise_((r > 11.5) & (r < 14.6), 2.4, (164, 170, 182), 1.2, 0.9)
    s.high = np.where(np.abs(r - 19.5) < 0.8, s.high - 1.2, s.high)
    s.colour[np.abs(r - 19.5) < 0.8] = DEEP
    for a in (-55, 0, 55):
        t = np.radians(180 + a)
        off = np.abs((xx - c) * np.sin(t) - (yy - c) * np.cos(t))
        ahead = (xx - c) * np.cos(t) + (yy - c) * np.sin(t)
        rib = (off < 1.8) & (ahead > 14.6) & (r < 24.5)
        s.high = np.where(rib, s.high + 1.6, s.high)
        s.light((off < 0.6) & (ahead > 15.5) & (ahead < 23.5))
    s.light((np.abs(r - 13) < 0.7) | (xx > 24.7) & (r < 25) & (r > 14.6))
    return {"pod-lid": s.picture(), "pod-lid-lights": s.lights()}


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    made = {**freighter(), **dock(), **station(), **shell(), **rail()}
    made |= {"puffs": puffs(), "nugget": nugget()}
    for name, make in (("bay", bay), ("finish", finish), ("field", field)):
        made |= {name + k: im for k, im in pieces(make).items()}
    made |= mace()
    # (Last: the pictures before them stay as they are.)
    made |= {**pod(), **pod_coil(), **pod_lid()}
    del made["field"]
    for name, im in made.items():
        im.save(os.path.join(OUT, name + ".png"), optimize=True)
        print(name, im.size)
    if len(sys.argv) > 1:
        sheet = Image.new("RGB", (1120, 1100), (8, 9, 14))
        x = y = high = 0
        for name, im in made.items():
            if name.endswith("-lights") and name != "field-lights":
                continue
            im = im.copy()
            if name + "-lights" in made:
                tint = Image.new("RGBA", im.size, (255, 130, 30, 255))
                tint.putalpha(made[name + "-lights"].getchannel("A"))
                im.alpha_composite(tint)
            k = 2 if im.width > 300 else 4
            im = im.resize((im.width * k, im.height * k), Image.NEAREST)
            if x + im.width > sheet.width:
                x, y, high = 0, y + high + 10, 0
            sheet.paste(im, (x, y), im)
            x, high = x + im.width + 12, max(high, im.height)
        sheet.save(os.path.join(sys.argv[1], "wasp-art.png"))
