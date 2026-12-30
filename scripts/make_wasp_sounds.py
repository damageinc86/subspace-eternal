#!/usr/bin/env python3
"""Makes Killer Wasp's own sounds (original, computed here; no samples):
kwstart.wav (a heavy guitar riff that ends in a sword clang), kwsword.wav (a
laser sword's swing), kwmace.wav (the mace swung round), kwdash.wav (the queen's
dash: a quiet slash), kwlaser.wav (the laser), kwround.wav (a round is won),
kwgo.wav (a round begins: the guitar says GOOO GO GO GO GOOOO), kwgate.wav (a station
shuts and works), kwpick.wav (left or right) and kwforge.wav (the upgrade is done).

    python3 scripts/make_wasp_sounds.py
"""
import os
import wave

import numpy as np

RATE = 22050
OUT = os.path.join(os.path.dirname(__file__), "..", "assets", "sounds")
rng = np.random.default_rng(7)


def string(freq, seconds, bright, damp):
    """A plucked string (Karplus-Strong)."""
    n = int(RATE * seconds)
    period = RATE / freq
    size = int(period)
    line = rng.uniform(-1, 1, size)
    for _ in range(int(bright)):
        line = (line + np.roll(line, 1)) / 2
    out = np.empty(n)
    for i in range(n):
        out[i] = line[i % size]
        line[i % size] = damp * (line[i % size] + line[(i + 1) % size]) / 2
    return out


def low(x, cut):
    """Keep what is below `cut` Hz (gentle slope)."""
    f = np.fft.rfft(x, 2 * len(x))
    hz = np.fft.rfftfreq(2 * len(x), 1 / RATE)
    return np.fft.irfft(f / (1 + (hz / cut) ** 4), 2 * len(x))[: len(x)]


def high(x, cut):
    return x - low(x, cut)


def chord(root, seconds, mute):
    """A power chord: root, fifth and octave, on two guitars."""
    damp = 0.93 if mute else 0.998
    out = np.zeros(int(RATE * seconds))
    for detune in (0.997, 1.004):
        for ratio, gain in ((1, 1.0), (1.498, 0.8), (2, 0.6)):
            out += gain * string(root * ratio * detune, seconds, 2, damp)
    fade = min(len(out), 200)
    out[-fade:] *= np.linspace(1, 0, fade)
    return out


def amp(x):
    """Heavy distortion, then a speaker."""
    x = high(x, 90)
    x = np.tanh(x * 9) + 0.35 * np.tanh(x * 40)
    return high(low(x, 3800), 70)


def drum(seconds=0.22):
    t = np.arange(int(RATE * seconds)) / RATE
    kick = np.sin(2 * np.pi * (48 * t + 9 * (1 - np.exp(-t * 32)))) * np.exp(-t * 17)
    return kick + 0.25 * rng.normal(size=len(t)) * np.exp(-t * 70)


def clang(seconds):
    """Two blades: bright partials that don't fit together, a hard start."""
    t = np.arange(int(RATE * seconds)) / RATE
    out = np.zeros(len(t))
    for hz, gain, decay in (
        (1180, 0.7, 4.0),
        (1873, 0.8, 4.6),
        (2741, 1.0, 5.0),
        (3390, 0.8, 6.0),
        (4522, 0.7, 7.5),
        (5871, 0.5, 9.0),
        (7313, 0.4, 12.0),
    ):
        for beat in (0, 6.5):
            out += gain * np.sin(2 * np.pi * (hz + beat) * t + hz) * np.exp(-t * decay * 0.5)
    out += 1.0 * high(rng.normal(size=len(t)), 2500) * np.exp(-t * 90)
    return out


def save(name, x, peak=0.9):
    """`x`: one row of samples, or two for left and right."""
    x = np.clip(x / np.abs(x).max() * peak, -1, 1)
    with wave.open(os.path.join(OUT, name), "wb") as w:
        w.setnchannels(x.ndim)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes((x.T * 32767).astype("<i2").tobytes())


def start():
    # E minor gallop: (beat, semitones over low E, sixteenths long, muted).
    step = 0.1
    riff = [
        (0, 0, 2, False), (2, 0, 1, True), (3, 0, 1, True), (4, 0, 2, True),
        (6, 3, 2, False), (8, 0, 1, True), (9, 0, 1, True), (10, 5, 2, False),
        (12, 6, 1, False), (13, 5, 1, False), (14, 3, 2, False), (16, 0, 9, False),
    ]
    total = int(RATE * 3.6)
    guitar, drums = np.zeros(total), np.zeros(total)
    for at, semi, long, mute in riff:
        c = chord(82.4 * 2 ** (semi / 12), long * step, mute)
        i = int(at * step * RATE)
        guitar[i : i + len(c)] += c
        d = drum()
        drums[i : i + len(d)] += d
    g = amp(guitar / 2.2)
    g *= np.interp(np.arange(total) / RATE, [0, 2.2, 2.9, 3.0], [1, 1, 0.15, 0])
    out = 0.55 * g / np.abs(g).max() + 0.4 * drums / np.abs(drums).max()
    c = clang(1.2)
    i = int(2.4 * RATE)
    out[i : i + len(c)] += (0.95 * c / np.abs(c).max())[: total - i]
    save("kwstart.wav", out)


def sword():
    t = np.arange(int(RATE * 0.42)) / RATE
    rise = np.exp(-(((t - 0.2) / 0.1) ** 2))
    hz = 95 + 85 * rise
    phase = 2 * np.pi * np.cumsum(hz) / RATE
    hum = sum(np.sin(phase * k + k) / k for k in (1, 2, 3, 5, 7))
    air = low(high(rng.normal(size=len(t)), 500), 2600) * rise
    ends = np.clip(np.minimum(t / 0.03, (t[-1] - t) / 0.08), 0, 1)
    save("kwsword.wav", (np.tanh(hum * 1.6) * (0.35 + rise) + 1.1 * air) * ends, 0.7)


def mace():
    t = np.arange(int(RATE * 0.4)) / RATE
    whirl = low(high(rng.normal(size=len(t)), 180), 1100)
    whirl *= np.sin(np.pi * t / t[-1]) * (1 + 0.8 * np.sin(2 * np.pi * 11 * t))
    chain = np.zeros(len(t))
    for at in (0.02, 0.09, 0.15, 0.21, 0.27):
        i = int(at * RATE)
        c = clang(0.05) * 0.05
        chain[i : i + len(c)] += c
    save("kwmace.wav", whirl + chain, 0.75)



def dash():
    """A quiet slash: air cut fast, and the thin ring of the edge."""
    t = np.arange(int(RATE * 0.3)) / RATE
    air = np.zeros(len(t))
    noise = rng.normal(size=len(t))
    # The hiss sweeps down as the blade goes by.
    for i, cut in enumerate((5200, 3800, 2600, 1700)):
        band = low(high(noise, cut * 0.6), cut)
        air += band * np.exp(-(((t - 0.05 - 0.035 * i) / 0.035) ** 2))
    ring = sum(np.sin(2 * np.pi * hz * t) for hz in (3150, 4270)) * np.exp(-t * 26)
    ring *= np.clip(t / 0.03, 0, 1)
    save("kwdash.wav", air / np.abs(air).max() + 0.12 * ring, 0.42)


def laser():
    """A crack, then a thick beam that dies away."""
    t = np.arange(int(RATE * 0.75)) / RATE
    hz = 70 + 900 * np.exp(-t * 14)
    phase = 2 * np.pi * np.cumsum(hz) / RATE
    beam = np.tanh(3 * sum(np.sin(phase * k * d) / k for k in (1, 2, 3) for d in (1, 1.007)))
    crack = high(rng.normal(size=len(t)), 1500) * np.exp(-t * 45)
    fizz = low(high(rng.normal(size=len(t)), 2500), 6000) * np.exp(-t * 6)
    save("kwlaser.wav", beam * np.exp(-t * 4.5) + 0.9 * crack + 0.3 * fizz, 0.85)


def won():
    """Three rising power chords and a held one, with a clang on top."""
    total = int(RATE * 2.2)
    guitar, drums = np.zeros(total), np.zeros(total)
    for at, semi, long in ((0, 3, 0.16), (0.18, 5, 0.16), (0.36, 7, 0.16), (0.54, 12, 1.5)):
        c = chord(82.4 * 2 ** (semi / 12), long, False)
        i = int(at * RATE)
        guitar[i : i + len(c)] += c
        d = drum()
        drums[i : i + len(d)] += d
    g = amp(guitar / 2.2)
    g *= np.interp(np.arange(total) / RATE, [0, 1.0, 2.1], [1, 1, 0])
    out = 0.6 * g / np.abs(g).max() + 0.4 * drums / np.abs(drums).max()
    c = clang(0.9)
    i = int(0.54 * RATE)
    out[i : i + len(c)] += 0.35 * c / np.abs(c).max()
    save("kwround.wav", out)



def gate():
    """The lid falls shut, then a hum that climbs until the upgrade is done."""
    t = np.arange(int(RATE * 2.5)) / RATE
    clunk = np.sin(2 * np.pi * 70 * t) * np.exp(-((t - 0.25) % 9) * 22) * (t > 0.25)
    clunk += 0.4 * low(rng.normal(size=len(t)), 1800) * np.exp(-np.abs(t - 0.25) * 60)
    slide = low(high(rng.normal(size=len(t)), 700), 2600) * (t < 0.25) * t * 3
    hz = 60 + 26 * t + 34 * np.clip(t - 1.1, 0, 2) ** 2
    phase = 2 * np.pi * np.cumsum(hz) / RATE
    hum = sum(np.sin(phase * k + k) / k for k in (1, 2, 3, 4, 6))
    hum *= np.clip((t - 0.3) / 0.5, 0, 1) * (0.35 + 0.65 * np.clip((t - 1.1) / 1.4, 0, 1))
    hum *= 1 + 0.35 * np.sin(2 * np.pi * (4 + 5 * t) * t)
    save("kwgate.wav", 1.3 * clunk + slide + 0.45 * hum, 0.6)


def pick():
    t = np.arange(int(RATE * 0.09)) / RATE
    save("kwpick.wav", np.sin(2 * np.pi * (900 + 2600 * t) * t) * np.exp(-t * 38), 0.4)


def forge():
    """A flash, a bright ring, and the hiss of the lid."""
    t = np.arange(int(RATE * 0.9)) / RATE
    ring = sum(np.sin(2 * np.pi * hz * t) * np.exp(-t * d) for hz, d in ((523, 5), (784, 5.5), (1047, 6), (1568, 8)))
    burst = low(rng.normal(size=len(t)), 5000) * np.exp(-t * 18)
    hiss = high(rng.normal(size=len(t)), 3000) * np.exp(-(((t - 0.25) / 0.13) ** 2))
    save("kwforge.wav", ring + 1.4 * burst + 0.6 * hiss, 0.7)


def crash(seconds):
    """A crash cymbal."""
    t = np.arange(int(RATE * seconds)) / RATE
    hiss = high(rng.normal(size=len(t)), 3500) * (0.75 * np.exp(-t * 2.4) + np.exp(-t * 22))
    wash = sum(np.sin(2 * np.pi * hz * t + hz) for hz in (3127, 4211, 5387, 6173, 7411, 8839)) * np.exp(-t * 3.2)
    return hiss / np.abs(hiss).max() + 0.09 * wash


def fm(p, s, bright, held, back, ratio=1.0):
    """A voice of the kind the consoles of 1990 had: a sine that bends itself
    (`back`) bends a second one (`ratio` times as high), and that one bends the
    third, which is heard. `bright` falls to `held` as the string rings."""
    depth = held + (bright - held) * np.exp(-s * 7)
    own, a, b = np.empty(len(p)), 0.0, 0.0
    turn = 2 * np.pi * p
    for i in range(len(p)):
        a, b = np.sin(turn[i] + back * (a + b) / 2), a
        own[i] = a
    middle = np.sin(turn * ratio + 0.75 * depth * own)
    return np.sin(turn + depth * middle)


def opl(p, s, bright, held, back, ratio=1.0, shape="abs"):
    """A voice of the FM chip on DOS sound cards: two waves only. The first
    bends itself (`back`) and the second, whose shape isn't a plain sine: its
    lower half folded up ("abs") or left out ("half"). Volumes go in steps."""
    depth = held + (bright - held) * np.exp(-s * 5)
    own, a, b = np.empty(len(p)), 0.0, 0.0
    turn = 2 * np.pi * p
    for i in range(len(p)):
        a, b = np.sin(turn[i] * ratio + back * (a + b) / 2), a
        own[i] = a
    x = np.sin(turn + np.round(depth * 8) / 8 * own)
    x = np.abs(x) * 2 - 1.27 if shape == "abs" else np.maximum(x, 0) * 2 - 0.64 if shape == "half" else x
    return np.round(x * 256) / 256


def opl_cymbal(seconds):
    """The chip's cymbal: two high square waves that chop each other, and its
    one-bit noise."""
    t = np.arange(int(RATE * seconds)) / RATE
    ring = ((t * 3460) % 1 < 0.5) ^ ((t * 5170) % 1 < 0.5) ^ ((t * 1235) % 1 < 0.25)
    hiss = np.repeat(rng.integers(0, 2, len(t) // 2 + 1), 2)[: len(t)]
    x = (ring * 1.0 - 0.5) * 0.7 + (hiss - 0.5) * 1.0
    return high(x, 2600) * np.exp(-t * 2.6)


def snare(seconds=0.2, clean=False):
    t = np.arange(int(RATE * seconds)) / RATE
    body = np.sin(2 * np.pi * (185 * t + 3 * (1 - np.exp(-t * 40)))) * np.exp(-t * 26)
    x = body + 0.8 * high(rng.normal(size=len(t)), 900) * np.exp(-t * 19)
    if clean:
        return x / np.abs(x).max()
    # A sample of few steps at a low rate.
    x = np.repeat(x[::3], 3)[: len(t)]
    return np.round(x / np.abs(x).max() * 20) / 20


def opl3(p, s, bright, held, back, ratio=1.0):
    """A voice of the later chip (Sound Blaster 16): four waves, as two pairs
    that sound together, the second one softer in the attack."""
    pair = opl(p * 1.0015, s, held * 0.8, held, back * 0.8, 1, "half")
    return fm(p, s, bright, held, back, ratio) + 0.6 * pair * np.minimum(1, s / 0.05)


def go16(name):
    """The round's start as a Sound Blaster 16 plays it: fuller voices, the two
    guitars left and right, clean 16-bit drums and a stereo echo."""
    total = int(RATE * 5.2)
    side, drums = np.zeros((2, total)), np.zeros((2, total))
    root, t = 415.3 / 4, np.arange(total) / RATE
    for at, long in ((0.0, 1.58), (1.68, 0.23), (1.96, 0.23), (2.22, 0.2), (2.48, 1.9)):
        n = int(long * RATE)
        s = np.arange(n) / RATE
        last = at > 2.4
        dive = -14 * np.clip((s - 0.6) / 1.3, 0, 1) ** 1.4 if last else np.zeros(n)
        shake = 0.2 * np.sin(2 * np.pi * 5.6 * s) * np.clip((s - 0.35) / 0.4, 0, 1)
        p = np.cumsum(root * 2 ** ((dive + shake) / 12)) / RATE
        ends = np.minimum(1, s / 0.004) * np.minimum(1, (long - s) / (1.0 if last else 0.09 if at == 0 else 0.025))
        i = int(at * RATE)
        bass = opl3(p, s, 5.0, 1.5, 0.9)
        lead = opl3(p * 4, s, 2.9, 1.6, 1.2)
        for k, off in enumerate((0.9975, 1.0025)):
            q = p * off + 0.31 * k
            x = opl3(q * 2, s, 4.0, 2.4, 1.2) + 0.75 * opl3(q * 2.9966, s, 3.4, 1.9, 1.1) + 0.5 * opl3(q * 4, s, 3.0, 1.8, 1.2, 2)
            side[k, i : i + n] += (0.5 * x + 0.45 * bass + 0.75 * lead) * ends
        d = drum()
        drums[:, i : i + len(d)] += d / np.abs(d).max() * (1 if at == 0 or last else 0.6)
        if 0 < at < 2.4:
            d = snare(0.24, clean=True)
            drums[:, i : i + len(d)] += 0.7 * d
    out = np.empty((2, total))
    side = np.array([high(low(x, 6500), 40) for x in side])
    side /= np.abs(side).max()
    # The echoes change sides.
    echo = side[::-1] * (t > 2.48) * 1.0
    first = side[::-1] * np.clip((t - 1.3) / 0.1, 0, 1) * (t < 1.6)
    out[:] = 0.62 * side
    for k in range(6):
        later = lambda x, by: np.array([low(np.concatenate([np.zeros(int(by * RATE)), y])[:total], 3400) for y in x])
        echo, first = later(echo, 0.27)[::-1] * 0.55, later(first, 0.15)[::-1] * 0.55
        out += 0.5 * echo + 0.45 * first * np.clip((t - 1.5) / 0.08, 0, 1)
    out += 0.36 * drums
    for k in range(2):
        c = crash(2.8)
        out[k, : len(c)] += 0.5 * c
    # (As loud as the others: the peaks are rounded off.)
    out = np.tanh(out / np.abs(out).max() * 2.0)
    save(name, out * np.clip((5.2 - t) / 0.8, 0, 1))


def go(kind="guitar", name="kwgo.wav"):
    """A round begins: GOOO GO GO GO GOOOOO on a metal guitar, with the note (G
    sharp) and the rhythm of the original's shout. It holds its note; only the
    last one dives on the whammy bar, and its echo fades out. A crash cymbal on
    the first beat (owner, 2026-12-30). `kind`: "guitar"; "card", the same on
    square waves and rougher; "speaker", one voice that is only on or off;
    "console", the FM voices, slap bass and sampled drums of a 16-bit console;
    "adlib", the FM chip of DOS sound cards; "sb16", its successor, in stereo."""
    if kind == "sb16":
        return go16(name)
    total = int(RATE * 5.2)
    rhythm, lead, drums = np.zeros(total), np.zeros(total), np.zeros(total)
    saw = lambda p: 2 * (p % 1) - 1
    root = 415.3 / 4
    for at, long in ((0.0, 1.58), (1.68, 0.23), (1.96, 0.23), (2.22, 0.2), (2.48, 1.9)):
        n = int(long * RATE)
        s = np.arange(n) / RATE
        last = at > 2.4
        dive = -14 * np.clip((s - 0.6) / 1.3, 0, 1) ** 1.4 if last else np.zeros(n)
        shake = 0.2 * np.sin(2 * np.pi * 5.6 * s) * np.clip((s - 0.35) / 0.4, 0, 1)
        p = np.cumsum(root * 2 ** ((dive + shake) / 12)) / RATE
        ends = np.minimum(1, s / 0.004) * np.minimum(1, (long - s) / (1.0 if last else 0.09 if at == 0 else 0.025))
        bite = rng.normal(size=n) * np.exp(-s * 130)
        beep = lambda q, wide=0.5: np.where(q % 1 < wide, 1.0, -1.0)
        i = int(at * RATE)
        # A power chord on two guitars.
        x = sum(g * saw(p * r * d + d * 7) for r, g in ((1, 1), (1.4983, 0.7), (2, 0.6)) for d in (0.9975, 1.0025))
        x = np.tanh(high(low(x, 2400), 110) * 1.7) + 0.5 * bite
        rhythm[i : i + n] += x * ends
        # And the note that the voice holds, on a third one.
        y = saw(p * 4) + 0.8 * saw(p * 4.012 + 0.4) + 0.4 * saw(p * 2)
        lead[i : i + n] += np.tanh(y * (1.6 + 1.2 * np.exp(-s * 5))) * ends
        if kind == "card":
            rhythm[i : i + n] = (0.5 * beep(p) + 0.4 * beep(p * 1.4983) + 0.5 * beep(p * 2.004, 0.3) + 0.3 * bite) * ends
            lead[i : i + n] = (beep(p * 4) + 0.5 * beep(p * 4.01 + 0.3, 0.25)) * ends
        elif kind == "adlib":
            x = opl(p * 2, s, 3.4, 2.4, 1.4) + 0.75 * opl(p * 2.9966, s, 3.0, 2.0, 1.3) + 0.6 * opl(p, s, 3.6, 2.2, 1.5, 2, "half")
            lead[i : i + n] = (opl(p * 4, s, 2.6, 1.6, 1.3, 1, "half") + 0.7 * opl(p * 4.012, s, 2.2, 1.4, 1.2, 2, "sine")) * ends
            rhythm[i : i + n] = 0.55 * x * ends
            # Its own drums: a sine that falls, and noise.
            d = np.sin(2 * np.pi * (52 * s + 5 * (1 - np.exp(-s * 38)))) * np.exp(-s * 15)
            if 0 < at < 2.4:
                d = 0.6 * d + 0.7 * opl_cymbal(long)[:n] * np.exp(-s * 16)
            drums[i : i + 400 + int(0.2 * RATE)] = 0
            drums[i : i + n] += 1.1 * d * np.minimum(1, (long - s) / 0.02)
        elif kind == "console":
            x = fm(p * 2, s, 4.2, 2.3, 1.1) + 0.8 * fm(p * 2.9966, s, 3.6, 1.9, 1.0) + 0.7 * fm(p * 2.006, s, 3.4, 2.0, 1.2, 3)
            bass = fm(p, s, 6.0, 1.3, 0.8) * (0.55 + 0.45 * np.exp(-s * 9))
            rhythm[i : i + n] = (0.42 * x + 1.0 * bass) * ends
            lead[i : i + n] = (fm(p * 4, s, 3.0, 1.7, 1.2) + 0.7 * fm(p * 4.014, s, 2.6, 1.5, 1.1, 2)) * ends
            if 0 < at < 2.4:
                d = snare()
                drums[i : i + len(d)] += 0.9 * d
        elif kind == "speaker":
            # One voice can't play a chord: it runs through its notes instead.
            step = (s * 60).astype(int) % 4
            run = np.array([4, 2, 4, 2.9966])[step]
            q = np.cumsum(root * run * 2 ** ((dive + shake) / 12)) / RATE
            lead[i : i + n] = beep(q) * ends
            rhythm[i : i + n] = 0
        d = drum()
        drums[i : i + len(d)] += d * (1 if at == 0 or last else 0.6)
    if kind == "guitar":
        g = 0.55 * low(high(rhythm, 80), 3200) + 0.5 * low(high(lead, 300), 3400)
    else:
        g = low(0.55 * rhythm + 0.5 * lead, 5200)
        if kind in ("console", "adlib"):
            g = high(g, 40)
    g /= np.abs(g).max()
    # The echo of the last note comes back every 0.27 seconds.
    tail = np.where(np.arange(total) > 2.48 * RATE, g, 0)
    out = 0.62 * g
    for k in range(6):
        tail = low(np.concatenate([np.zeros(int(0.27 * RATE)), tail])[:total], 2600) * 0.55
        out += 0.5 * tail
    # And a slight one of the first note's end, so that it doesn't stop dead.
    at = np.arange(total) / RATE
    tail = g * np.clip((at - 1.3) / 0.1, 0, 1) * (at < 1.6)
    for k in range(4):
        tail = low(np.concatenate([np.zeros(int(0.15 * RATE)), tail])[:total], 2400) * 0.55
        out += 0.55 * tail * np.clip((at - 1.5) / 0.08, 0, 1)
    out += 0.38 * drums / np.abs(drums).max()
    c = crash(2.6) if kind != "adlib" else 0.8 * opl_cymbal(2.6)
    out[: len(c)] += 0.5 * c
    out *= np.clip((5.2 - np.arange(total) / RATE) / 0.8, 0, 1)
    if kind != "guitar":
        # Few steps and a low rate, as those cards had.
        out = np.repeat(out[::2], 2)[:total]
        steps = {"card": 24, "speaker": 10, "console": 110, "adlib": 110}[kind]
        out = low(np.round(out / np.abs(out).max() * steps) / steps, 6500)
    save(name, out)


if __name__ == "__main__":
    start()
    sword()
    mace()
    dash()
    laser()
    won()
    gate()
    pick()
    forge()
    go()
