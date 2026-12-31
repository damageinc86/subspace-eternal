#!/usr/bin/env python3
"""Killer Wasp's other sounds as a DOS game of 1994 would play them (owner,
2026-12-30, who took all nine): kwstart (the roles are picked: a gallop in E,
then two blades), kwround (a round is won), kwsword, kwmace, kwdash (the queen's
dash), kwlaser, kwgate (a station shuts and works), kwpick (left or right) and
kwforge (the upgrade is done); and kwrumble, the freighter on its rails, which plays
round and round. The chip is `make_round_start_opl.Card`; that
script makes the other two, a round's start and a match's end.

    python3 scripts/make_wasp_opl_sounds.py [folder]

Without a folder it makes the game's own, in `assets/sounds`.
"""
import math
import os
import sys
import wave

import numpy as np

from loudness import PRIZE
from make_round_start_opl import BASS, CHUNK, CRASH, GUITAR, KICK, RATE, SNARE, Card

STEP = 1 / 280  # how often voices are bent and faded

# (See make_round_start_opl for what the numbers are.) All of these hold, and
# are faded by the player.
HUM = ((0x21, 0x14, 0xF0, 0x05, 0), (0x21, 0x00, 0xF0, 0x05, 0), 0x0A)
BUZZ = ((0x21, 0x0E, 0xF0, 0x08, 0), (0x21, 0x00, 0xF0, 0x08, 1), 0x08)
AIR = ((0x2C, 0x00, 0xF0, 0x0A, 0), (0x22, 0x00, 0xF0, 0x0A, 0), 0x0E)
ARC = ((0x21, 0x12, 0xF0, 0x08, 0), (0x21, 0x00, 0xF0, 0x08, 1), 0x0A)
ZAP = ((0x21, 0x0A, 0xF0, 0x08, 0), (0x21, 0x00, 0xF0, 0x08, 0), 0x0A)
STEEL = ((0x01, 0x1A, 0xF4, 0xF5, 0), (0x01, 0x00, 0xF4, 0xF5, 0), 0x08)
CLINK = ((0x01, 0x18, 0xF9, 0xF9, 0), (0x01, 0x00, 0xF9, 0xF9, 0), 0x08)
CHIME = ((0x04, 0x1E, 0xF4, 0xF5, 0), (0x01, 0x00, 0xF4, 0xF5, 0), 0x02)
BLIP = ((0x02, 0x18, 0xF8, 0xF8, 0), (0x01, 0x00, 0xF8, 0xF8, 2), 0x04)


class Player:
    """Notes on as many cards as they need, all together."""

    def __init__(self, seconds):
        self.seconds, self.notes = seconds, []

    def note(self, at, long, instrument, hz, quiet=0):
        """`hz` and `quiet` (steps of 0.75 dB): numbers, or what they are `s`
        seconds into the note."""
        num = lambda f: f if callable(f) else (lambda s: f)
        self.notes.append((at, long, instrument, num(hz), num(quiet)))

    def drum(self, at, quiet=0, snare=False):
        if snare:
            self.note(at, 0.2, SNARE, 210, quiet)
        else:
            self.note(at, 0.2, KICK, lambda s: 46 + 120 * math.exp(-s * 38), quiet)

    def clang(self, at, quiet=0):
        """Two blades."""
        for hz, q in ((1180, 6), (1873, 4), (2741, 0), (3390, 4), (4522, 6), (1187, 9), (2748, 6)):
            self.note(at, 1.2, STEEL, hz, quiet + q)
        self.note(at, 0.06, AIR, 1500, quiet + 4)

    def play(self):
        ends, places = [], []
        for n in sorted(self.notes, key=lambda n: n[0]):
            v = next((i for i, e in enumerate(ends) if e <= n[0] + 1e-9), len(ends))
            if v == len(ends):
                ends.append(0)
            # (A little time to ring out.)
            ends[v] = n[0] + n[1] + 0.15
            places.append((v, n))
        cards = [Card() for _ in range(-(-len(ends) // 9))]
        done = 0
        for k in range(int(self.seconds / STEP)):
            t = k * STEP
            for v, (at, long, instrument, hz, quiet) in places:
                c, w, s = cards[v // 9], v % 9, t - at
                if -1e-9 <= s < STEP - 1e-9:
                    c.off(w)
                    c.load(w, instrument, int(max(0, quiet(0))))
                    c.pitch(w, hz(0))
                elif STEP - 1e-9 <= s < long:
                    c.pitch(w, hz(s))
                    c.quiet(w, int(max(0, quiet(s))))
                elif long <= s < long + STEP:
                    c.off(w)
            to = int((k + 1) * STEP * RATE)
            for c in cards:
                c.run(to - done)
            done = to
        return sum(np.frombuffer(bytes(c.out), "<i2").astype(float) for c in cards)


def save(name, x, loud):
    c = Card()
    c.out = bytearray((x * 15000 / np.abs(x).max()).astype("<i2").tobytes())
    c.save(name, 0.9, 0.03, loud)


def chord(p, at, long, root, quiet=0):
    """A power chord on the chip's guitars."""
    for ratio, instrument, q in ((1, CHUNK, 0), (1.4983, CHUNK, 3), (2, GUITAR, 3), (2.009, GUITAR, 6)):
        p.note(at, long, instrument, root * ratio, quiet + q if not callable(quiet) else lambda s, q=q: quiet(s) + q)


def start():
    """The roles are picked: the same gallop in E, then the clang."""
    p, step = Player(3.6), 0.1
    riff = [
        (0, 0, 2, False), (2, 0, 1, True), (3, 0, 1, True), (4, 0, 2, True),
        (6, 3, 2, False), (8, 0, 1, True), (9, 0, 1, True), (10, 5, 2, False),
        (12, 6, 1, False), (13, 5, 1, False), (14, 3, 2, False), (16, 0, 9, False),
    ]
    for at, semi, long, mute in riff:
        root, t = 82.4 * 2 ** (semi / 12), at * step
        held = long * step * (0.45 if mute else 0.93)
        last = long == 9
        chord(p, t, held, root, (lambda s: max(0, s - 0.55) * 50) if last else 5 if mute else 0)
        p.note(t, held, BASS, root / 2, 6)
        p.drum(t, 2, snare=at in (6, 14))
    p.note(0, 1.2, CRASH, 530, 10)
    p.clang(2.4, 5)
    return p.play(), PRIZE


def won():
    """A round is won: three rising chords and a held one."""
    p = Player(2.2)
    for at, semi, long in ((0, 3, 0.15), (0.18, 5, 0.15), (0.36, 7, 0.15), (0.54, 12, 1.5)):
        root = 82.4 * 2 ** (semi / 12)
        last = long > 1
        chord(p, at, long, root, (lambda s: max(0, s - 0.5) * 38) if last else 0)
        p.note(at, long, GUITAR, root * 4, (lambda s: 5 + max(0, s - 0.5) * 38) if last else 5)
        p.note(at, long, BASS, root / 2, 6)
        p.drum(at, 2)
    p.drum(0.36, 4, snare=True)
    p.note(0.54, 1.4, CRASH, 530, 8)
    p.clang(0.54, 15)
    return p.play(), PRIZE


def swell(s, mid, wide, deep):
    """Quiet, loud round `mid`, quiet."""
    return deep * min(1, abs(s - mid) / wide)


def swing(s):
    """The blade goes by: 0, 1 in the middle of the swing, 0."""
    return math.exp(-(((s - 0.2) / 0.11) ** 2))


def sword():
    """A blade of electricity: a low buzz (owner: no whoosh)."""
    p = Player(0.46)
    hz = lambda s: 58 + 16 * swing(s)
    # It flickers, as a loose contact does.
    rng = np.random.default_rng(4)
    flick = rng.integers(0, 9, 200)
    jump = lambda s, k=0: int(flick[int(s * 55 + k) % 200])
    for ratio, i, q in ((1, ARC, 0), (1.006, ARC, 2), (2, ARC, 3), (3.01, ARC, 9)):
        p.note(0, 0.44, i, lambda s, r=ratio: r * hz(s), lambda s, q=q, k=ratio: q + 10 * (1 - swing(s)) + 0.8 * jump(s, 7 * k))
    p.note(0, 0.44, AIR, lambda s: 2 * hz(s), lambda s: 27 + 14 * (1 - swing(s)) + 2 * jump(s, 50))
    return p.play(), PRIZE - 0.5


def arc_sword():
    """The same without the chip: a real arc. Mains hum with sharp edges, and in
    every half wave the air breaks down with a burst of crackle."""
    n = int(0.46 * RATE)
    rng = np.random.default_rng(9)
    t = np.arange(n) / RATE
    by = np.exp(-(((t - 0.2) / 0.11) ** 2))
    p = np.cumsum(58 + 16 * by) / RATE
    # Its overtones make the buzz: strongest from 120 to 700 Hz.
    hum = np.zeros(n)
    for k in range(1, 40):
        at = 60 * k
        gain = min(1, at / 170) ** 1.5 / (1 + (at / 620) ** 2) * (1 if k % 2 == 0 else 0.7)
        hum += gain * np.sin(2 * np.pi * k * p + 0.4 * k * k)
    hum /= hum.std()
    # The bursts: just after each half wave begins, no two alike.
    half = (2 * p) % 1
    each = rng.uniform(0.35, 1, int(2 * p[-1]) + 2)[(2 * p).astype(int)]
    f = np.fft.rfftfreq(n, 1 / RATE)
    hiss = np.fft.irfft(np.fft.rfft(rng.normal(size=n)) * (np.exp(-(((f - 1900) / 1300) ** 2)) + 0.4 * np.exp(-(((f - 4800) / 1700) ** 2))), n)
    crackle = hiss / hiss.std() * np.exp(-half * 5.5) * each
    # A few loud snaps.
    for at in (0.05, 0.14, 0.19, 0.235, 0.31):
        i, m = int(at * RATE), int(0.008 * RATE)
        crackle[i : i + m] += rng.normal(size=m) * np.linspace(1, 0, m) ** 2 * 3
    out = (hum * (0.75 + 0.25 * each) + 0.42 * crackle) * (0.22 + 0.78 * by) * np.minimum(1, t / 0.01) * np.minimum(1, (0.46 - t) / 0.07)
    return out, PRIZE - 0.5


def live_sword(kind="wire"):
    """Electricity that buzzes slowly, faintly, for the whole swoop (0.4
    seconds). Nothing in it may knock or ring out, or it sounds like wood on
    wood (owner of a first try): the hum never stops, and only the sizzle on it
    swells and sinks. "wire": a live wire, hum and sizzle. "plasma": a blade of
    light, two hums that beat against each other."""
    long = 0.48
    n = int(long * RATE)
    rng = np.random.default_rng(21)
    t = np.arange(n) / RATE
    f = np.fft.rfftfreq(n, 1 / RATE)
    by = np.exp(-(((t - 0.21) / 0.13) ** 2))
    band = lambda mid, wide: (lambda z: z / z.std())(
        np.fft.irfft(np.fft.rfft(rng.normal(size=n)) * np.exp(-(((f - mid) / wide) ** 2)), n))

    def hum(hz, bright):
        """Mains hum: its even overtones, sharp ones too, and all of them in
        step, which is what makes it sting."""
        p = np.cumsum(hz * (1 + 0.10 * by)) / RATE
        x = sum(min(1, k * hz / 200) / (1 + (k * hz / bright) ** 1.6) * np.sin(2 * np.pi * k * p) * (1 if k % 2 == 0 else 0.45)
                for k in range(1, int(7000 / hz)))
        return x / x.std()

    if kind == "wire":
        slow = np.cumsum(19 + 5 * by) / RATE
        # The current swells over most of each beat and only then lets go.
        swell_ = np.clip(0.5 + 0.9 * np.sin(2 * np.pi * slow), 0, 1) ** 1.4
        fizz = band(3600, 1700) + 0.7 * band(6500, 2200)
        # Sizzle isn't smooth: it breaks up a few hundred times a second, in
        # step with the hum.
        chop = 0.35 + 0.65 * (np.cumsum(120 * (1 + 0.10 * by)) / RATE % 1 < 0.45)
        x = 0.55 * hum(60, 1500) * (0.7 + 0.3 * swell_) + 0.75 * fizz * chop * swell_
    else:
        x = hum(55, 1100) + 0.9 * hum(63.5, 1500) + 0.5 * hum(110.7, 2400)
        x = np.tanh(0.55 * x) + 0.16 * band(4200, 1900) * (0.6 + 0.4 * np.abs(x) / np.abs(x).max())
    return x * (0.5 + 0.5 * by) * np.minimum(1, t / 0.025) * np.minimum(1, (long - t) / 0.09), PRIZE - 8


def saber(arcs=0.5, base=46):
    """A Tesla coil mixed with a light sabre, low (owner): a thick hum that
    bends as the blade goes by, and arcs that fire in step with it. `arcs`: how
    much of the coil."""
    long = 0.5
    n = int(long * RATE)
    rng = np.random.default_rng(33)
    t = np.arange(n) / RATE
    f = np.fft.rfftfreq(n, 1 / RATE)
    by = np.exp(-(((t - 0.21) / 0.12) ** 2))
    # Up as it comes, down as it goes.
    bend = 1 + 0.20 * by - 0.10 * np.clip((t - 0.21) / 0.25, 0, 1)
    turns = lambda hz: np.cumsum(hz * bend) / RATE

    def shape(x, *bumps):
        g = sum(a * np.exp(-((np.log2(np.maximum(f, 1) / mid) / wide) ** 2)) for mid, wide, a in bumps)
        return np.fft.irfft(np.fft.rfft(x) * g, n)

    saw = lambda p: 2 * (p % 1) - 1
    # The blade: saws a little apart, whose beats make it live; the body is low.
    blade = saw(turns(base * 2)) + 0.9 * saw(turns(base * 2 * 1.035) + 0.3) + 0.8 * saw(turns(base) + 0.6) + 0.5 * saw(turns(base * 3.02))
    blade = np.tanh(1.3 * shape(blade, (105, 0.75, 0.6), (240, 0.8, 1.0), (620, 0.9, 1.3), (1600, 0.9, 0.6)))
    # The coil: at every turn of the hum the air tears, no two alike; some of
    # the arcs miss.
    p = turns(base * 2)
    k = p.astype(int)
    each = np.where(rng.uniform(size=k[-1] + 1) < 0.18, 0.12, rng.uniform(0.5, 1, k[-1] + 1))[k]
    tear = shape(rng.normal(size=n), (900, 0.9, 1.0), (2300, 0.8, 0.8), (4800, 0.7, 0.35))
    tear = np.tanh(1.6 * tear / tear.std() * np.exp(-(p % 1) * 3.2) * each)
    x = blade / blade.std() + arcs * tear / tear.std() * (0.55 + 0.45 * by)
    x = np.tanh(0.6 * x)
    return x * (0.34 + 0.66 * by) * np.minimum(1, t / 0.03) * np.minimum(1, (long - t) / 0.1), PRIZE - 6.5


def mace():
    p = Player(0.4)
    p.note(0, 0.38, AIR, lambda s: 90 + 110 * math.sin(math.pi * s / 0.38),
           lambda s: 5 + swell(s, 0.2, 0.2, 26) + 7 * (1 - math.sin(2 * math.pi * 11 * s)))
    p.note(0, 0.38, HUM, lambda s: 60 + 45 * math.sin(math.pi * s / 0.38), lambda s: 8 + swell(s, 0.2, 0.2, 20))
    for i, at in enumerate((0.02, 0.09, 0.15, 0.21, 0.27)):
        p.note(at, 0.04, CLINK, (2741, 3390, 2480, 3150, 2741)[i], 8)
        p.note(at, 0.04, CLINK, (4522, 5170, 4100, 4800, 4522)[i], 12)
    return p.play(), PRIZE - 0.5


def dash():
    p = Player(0.3)
    p.note(0, 0.26, AIR, lambda s: 1500 * math.exp(-s * 9), lambda s: swell(s, 0.05, 0.05, 14) if s < 0.05 else (s - 0.05) * 240)
    p.note(0.01, 0.28, STEEL, 3150, lambda s: 16 + s * 60)
    p.note(0.01, 0.28, STEEL, 4270, lambda s: 19 + s * 60)
    return p.play(), PRIZE - 2.5


def laser():
    p = Player(0.75)
    fall = lambda s: 70 + 900 * math.exp(-s * 14)
    for off, q in ((1, 0), (1.007, 2), (2.003, 7)):
        p.note(0, 0.74, ZAP, lambda s, off=off: off * fall(s), lambda s, q=q: q + s * 44)
    p.note(0, 0.7, BUZZ, lambda s: 4 * fall(s), lambda s: 14 + s * 70)
    p.note(0, 0.07, AIR, 1800, lambda s: 8 + s * 420)
    return p.play(), PRIZE + 1


def gate():
    """Shut with a clunk, then a hum that climbs until the upgrade is done."""
    p = Player(2.5)
    p.note(0, 0.25, AIR, lambda s: 260 + 500 * s, lambda s: 28 - s * 45)
    p.drum(0.25)
    p.note(0.25, 0.3, STEEL, 311, 5)
    p.note(0.25, 0.3, STEEL, 467, 8)
    climb = lambda s: 60 + 26 * (s + 0.3) + 34 * max(0, s - 0.8) ** 2
    shake = lambda s: 4 * (0.5 + 0.5 * math.sin(2 * math.pi * (4 + 5 * s) * s))
    for ratio, i, q in ((1, HUM, 2), (1.01, HUM, 4), (2, BUZZ, 12), (4.02, BUZZ, 20)):
        p.note(0.3, 2.18, i, lambda s, r=ratio: r * climb(s), lambda s, q=q: q + 16 * max(0, 1 - s / 2) + shake(s))
    return p.play(), PRIZE - 1.5


def pick():
    p = Player(0.12)
    p.note(0, 0.035, BLIP, 990)
    p.note(0.035, 0.06, BLIP, 1480)
    return p.play(), PRIZE - 5


def forge():
    """The upgrade is done: a chord run up at once, as chips do, and it opens."""
    p = Player(0.9)
    for i, hz in enumerate((523, 659, 784, 1047, 1319, 1568)):
        p.note(i * 0.036, 0.85 - i * 0.036, CHIME, hz, lambda s, i=i: 2 + s * 14)
        p.note(i * 0.036, 0.85 - i * 0.036, CHIME, hz * 1.006, lambda s: 7 + s * 14)
    p.note(0, 0.1, AIR, 900, lambda s: 8 + s * 200)
    p.note(0.14, 0.3, AIR, 1500, lambda s: 20 + swell(s, 0.12, 0.12, 24))
    return p.play(), PRIZE


def rumble():
    """The freighter pushed along its rails, the only one that isn't the chip's:
    a roar like the original's engine (`thrust.wa2`), which is rolling noise and
    no note at all, a little deeper; and now and then steel scrapes on steel,
    faintly (owner). It is made as a ring, so its end runs into its beginning."""
    n = 11 * RATE
    rng = np.random.default_rng(11)
    t, hz = np.arange(n) / RATE, np.fft.rfftfreq(n, 1 / RATE)

    def noise(shape):
        """Noise whose loudness at each frequency is `shape`."""
        f = shape * np.exp(2j * np.pi * rng.uniform(size=len(shape)))
        x = np.fft.irfft(f, n)
        return x / np.sqrt((x**2).mean())

    with wave.open("assets/sounds/thrust.wa2") as w:
        engine = (np.frombuffer(w.readframes(1 << 30), np.uint8).astype(float) - 128) / 128
        rate = w.getframerate()
    loud = np.abs(np.fft.rfft(engine * np.hanning(len(engine)))) ** 2
    # Smoothed, or its few seconds would ring as notes.
    loud = np.sqrt(np.convolve(loud, np.hanning(15) / np.hanning(15).sum(), "same"))
    at = np.fft.rfftfreq(len(engine), 1 / rate) * 0.86
    roar = noise(np.interp(hz, at, loud, right=0))
    # It labours: never quite even. (Whole waves in the ring.)
    heave = 1 + 0.16 * np.sin(2 * np.pi * 7 * t / 11) + 0.10 * np.sin(2 * np.pi * 17 * t / 11 + 1)
    out = roar * heave
    # What the wheels do to the rails: grit above it, very soft.
    out += 0.05 * noise(np.exp(-(((hz - 420) / 260) ** 2))) * (1 + 0.6 * np.sin(2 * np.pi * 23 * t / 11))

    scrapes = np.zeros(n)
    for start, took, tune, slips in ((1.3, 1.1, 1.0, 31), (3.7, 0.6, 1.21, 44), (5.1, 1.5, 0.87, 26), (7.6, 0.5, 1.33, 52), (8.9, 1.2, 0.95, 35)):
        m = int(took * RATE)
        s = np.arange(m) / RATE
        f = np.fft.rfftfreq(m, 1 / RATE)
        x = np.zeros(m)
        # Steel plates ring at tones that don't belong together, each a blurred
        # band, not a note; and the rubbing itself hisses.
        for tone, wide, gain in ((1180, 60, 0.7), (1730, 90, 1.0), (2610, 120, 0.9), (3440, 170, 0.6), (4720, 260, 0.4), (3300, 1500, 0.8)):
            z = np.fft.irfft(np.fft.rfft(rng.normal(size=m)) * np.exp(-(((f - tone * tune) / wide) ** 2)), m)
            x += gain * z / np.sqrt((z**2).mean())
        # It catches and lets go, unevenly.
        grab = np.interp(s, np.arange(0, took + 0.1, 1 / slips), rng.uniform(0.1, 1, len(np.arange(0, took + 0.1, 1 / slips))))
        x *= grab**1.6 * np.sin(np.pi * s / took) ** 1.3
        i = int(start * RATE)
        scrapes[i : i + m] += x / np.abs(x).max()
    # (As full as the original's: its peaks are rounded off.)
    out = np.tanh(out / out.std() * 0.62)
    return out + 0.12 * scrapes, 0.8


ALL = {"kwrumble": rumble, "kwstart": start, "kwround": won, "kwsword": sword, "kwmace": mace, "kwdash": dash, "kwlaser": laser,
       "kwgate": gate, "kwpick": pick, "kwforge": forge}

if __name__ == "__main__":
    for name, make in ALL.items():
        # (How loud: in dB to the ear. The rumble: its peak.)
        x, loud = make()
        path = os.path.join(sys.argv[1] if len(sys.argv) > 1 else "assets/sounds", name + ".wav")
        if make is rumble:
            # (What plays round and round has no end to fade.)
            with wave.open(path, "wb") as w:
                w.setnchannels(1)
                w.setsampwidth(2)
                w.setframerate(RATE)
                w.writeframes((x / np.abs(x).max() * loud * 32767).astype("<i2").tobytes())
        else:
            save(path, x, loud)
        print(name, round(len(x) / RATE, 2))
