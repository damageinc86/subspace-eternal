#!/usr/bin/env python3
"""Makes Killer Wasp's placeholder pictures (original, computed here): the
freighter, its docks and the upgrade stations. Each is a relief of metal lit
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
    def __init__(self, w, h):
        self.w, self.h = w, h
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
        dirt = nd.gaussian_filter(rng.normal(size=self.high.shape), S * 1.6)
        dirt = 1 + 0.07 * dirt / dirt.std()
        grain = 1 + 0.03 * nd.gaussian_filter1d(rng.normal(size=self.high.shape), S * 2, axis=1) * 3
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


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    made = {**freighter(), **dock(), **station(), **shell()}
    for name, im in made.items():
        im.save(os.path.join(OUT, name + ".png"), optimize=True)
        print(name, im.size)
    if len(sys.argv) > 1:
        sheet = Image.new("RGB", (1000, 900), (8, 9, 14))
        x = y = 10
        for name in ("freighter", "dock", "station", "shell"):
            im = made[name].copy()
            tint = Image.new("RGBA", im.size, (255, 130, 30, 255))
            tint.putalpha(made[name + "-lights"].getchannel("A"))
            im.alpha_composite(tint)
            im = im.resize((im.width * 4, im.height * 4), Image.NEAREST)
            if x + im.width > 1000:
                x, y = 10, y + 380 if y > 10 else 385
            sheet.paste(im, (x, y), im)
            x += im.width + 12
        sheet.save(os.path.join(sys.argv[1], "wasp-art.png"))
