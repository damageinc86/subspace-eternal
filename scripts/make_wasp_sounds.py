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
    x = np.clip(x / np.abs(x).max() * peak, -1, 1)
    with wave.open(os.path.join(OUT, name), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes((x * 32767).astype("<i2").tobytes())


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


# Notes of the round's start: when, how long, semitones from A3.
GO = ((0.0, 0.62, 12), (0.66, 0.3, 10), (0.99, 0.3, 7), (1.32, 0.3, 5), (1.65, 1.35, 0))


def go(kind="synth", name="kwgo.wav"):
    """A round begins: GOOO GO GO GO GOOOOO as long held notes that step down,
    with an echo, and just a touch of the whammy bar at the end of each (owner,
    2026-12-30). `kind`: "speaker" (a PC's: one bare square wave), "synth" (a
    MIDI lead) or "guitar" (a MIDI guitar)."""
    total = int(RATE * 4.2)
    dry = np.zeros(total)
    saw = lambda p: 2 * (p % 1) - 1
    square = lambda p, wide: np.where(p % 1 < wide, 1.0, -1.0)
    for at, long, semi in GO:
        n = int(long * RATE)
        s = np.arange(n) / RATE
        last = long > 1
        # Held, then it sinks a little: most on the last one.
        sink = -np.clip((s - long * 0.55) / (long * 0.45), 0, 1) ** 1.6 * (3.0 if last else 0.7)
        shake = 0.18 * np.sin(2 * np.pi * 5.5 * s) * np.clip((s - 0.25) / 0.3, 0, 1)
        hz = 220 * 2 ** ((semi + sink + shake) / 12)
        p = np.cumsum(hz) / RATE
        if kind == "speaker":
            x = square(p, 0.5)
        elif kind == "synth":
            # Two pulses that beat against each other, and one an octave down.
            wide = 0.36 + 0.12 * np.sin(2 * np.pi * 0.9 * (s + at))
            x = square(p, wide) + square(p * 1.006 + 0.2, 0.5) + 0.7 * square(p / 2, 0.5) + 0.5 * saw(p * 0.996)
        else:
            x = sum(g * saw(p * r * d) for r, g in ((1, 1), (1.4983, 0.55), (0.5, 0.6)) for d in (0.998, 1.003))
            x = np.tanh(low(x, 2600) * 1.6)
        edge = np.minimum(1, s / 0.008) * np.minimum(1, (long - s) / (0.45 if last else 0.04))
        i = int(at * RATE)
        dry[i : i + n] += x * edge * (0.8 + 0.2 * np.exp(-s * 6))
    dry = low(dry, {"speaker": 6500, "synth": 4200, "guitar": 3200}[kind])
    # The echo comes back every 0.24 seconds, softer and duller.
    out, back = dry.copy(), dry
    for k in range(5):
        back = low(np.concatenate([np.zeros(int(0.24 * RATE)), back])[:total], 2800) * 0.46
        out += back
    out *= np.clip((4.2 - np.arange(total) / RATE) / 0.4, 0, 1)
    save(name, out, 0.62)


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
