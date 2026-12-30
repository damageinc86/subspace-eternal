#!/usr/bin/env python3
"""Killer Wasp's round start as a DOS game of 1994 would play it on an AdLib or
Sound Blaster (owner, 2026-12-30: "like raptor call of the shadows"): our own
tune and our own instruments, played by an emulator of the chip itself.

    pip install pyopl      (a tool only: nothing of it is in the game)
    python3 scripts/make_round_start_opl.py [file.wav]

Without a name it makes the game's `assets/sounds/kwgo.wav`.

Nine voices of two waves each, bent and faded 140 times a second, as the sound
libraries of those games did; the echo is a second, softer voice that is late.
"""
import math
import sys
import wave

import numpy as np
import pyopl

RATE = 44100
TICK = 1 / 140
SLOT = (0, 1, 2, 8, 9, 10, 16, 17, 18)

# Instruments: modulator and carrier, each (sustain, tremolo and multiple;
# softness; attack and decay; sustain level and release; wave form), and the
# modulator's feedback.
GUITAR = ((0x21, 0x10, 0xF1, 0x13, 0), (0x21, 0x02, 0xF1, 0x05, 1), 0x0E)
CHUNK = ((0x21, 0x0C, 0xF2, 0x25, 1), (0x22, 0x04, 0xF2, 0x26, 0), 0x0C)
BASS = ((0x01, 0x0E, 0xF5, 0x55, 0), (0x21, 0x00, 0xF4, 0x58, 0), 0x0A)
KICK = ((0x00, 0x0A, 0xF8, 0xF8, 0), (0x00, 0x00, 0xF7, 0xF8, 0), 0x06)
SNARE = ((0x0C, 0x00, 0xF6, 0xF6, 0), (0x02, 0x02, 0xF7, 0xF7, 0), 0x0E)
HAT = ((0x0C, 0x00, 0xF8, 0xF8, 2), (0x0F, 0x10, 0xFA, 0xFA, 0), 0x0E)
CRASH = ((0x2E, 0x00, 0xF0, 0x02, 0), (0x07, 0x02, 0xF4, 0xF4, 1), 0x0E)


class Card:
    def __init__(self):
        self.chip = pyopl.opl(RATE, sampleSize=2, channels=1)
        self.out = bytearray()
        self.high = [0] * 9
        self.soft = [0] * 9
        self.chip.writeReg(0x01, 0x20)
        self.chip.writeReg(0xBD, 0x00)

    def load(self, v, instrument, quiet=0):
        a, b, back = instrument
        for off, (mult, soft, ad, sr, form) in ((SLOT[v], a), (SLOT[v] + 3, b)):
            if off == SLOT[v] + 3:
                self.soft[v] = soft
                soft = min(63, soft + quiet)
            for reg, val in ((0x20, mult), (0x40, soft), (0x60, ad), (0x80, sr), (0xE0, form)):
                self.chip.writeReg(reg + off, val)
        self.chip.writeReg(0xC0 + v, back)

    def pitch(self, v, hz, on=True):
        block = 0
        while hz * 2 ** (20 - block) / 49716 > 1023:
            block += 1
        f = int(hz * 2 ** (20 - block) / 49716)
        self.high[v] = block << 2 | f >> 8
        self.chip.writeReg(0xA0 + v, f & 255)
        self.chip.writeReg(0xB0 + v, self.high[v] | (0x20 if on else 0))

    def off(self, v):
        self.chip.writeReg(0xB0 + v, self.high[v])

    def quiet(self, v, more):
        self.chip.writeReg(0x43 + SLOT[v], min(63, self.soft[v] + more))

    def run(self, samples):
        while samples > 0:
            n = min(512, samples)
            buf = bytearray(n * 2)
            self.chip.getSamples(buf)
            self.out += buf
            samples -= n


    def save(self, path):
        x = np.frombuffer(bytes(self.out), "<i2").astype(float)
        # The card's output let no standing voltage through.
        f = np.fft.rfft(x, 2 * len(x))
        hz = np.fft.rfftfreq(2 * len(x), 1 / RATE)
        x = np.fft.irfft(f * (hz / 45) ** 4 / (1 + (hz / 45) ** 4), 2 * len(x))[: len(x)]
        x *= np.minimum(1, np.arange(len(x), 0, -1) / (0.5 * RATE)) * 29000 / np.abs(x).max()
        with wave.open(path, "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(RATE)
            w.writeframes(x.astype("<i2").tobytes())


STEP = 0.14  # a sixteenth
NOTE = 415.3
# Lead: from step, steps long.
GO = ((0, 11.2), (12, 1.6), (14, 1.6), (16, 1.6), (18, 15))
LAST = 18


def bend(t):
    """Semitones at time `t`: a shake on what is held, and the last note's dive."""
    for at, long in GO:
        s = t - at * STEP
        if 0 <= s < long * STEP + 0.6:
            shake = 0.22 * math.sin(2 * math.pi * 6 * s) * min(1, max(0, (s - 0.35) / 0.3))
            dive = -15 * min(1, max(0, (s - 0.62) / 1.35)) ** 1.4 if at == LAST else 0
            return shake + dive
    return 0


def main(path):
    c = Card()
    # 0 lead, 1 its twin, 2 and 3 the chord, 4 bass, 5 kick, 6 snare and hat, 7
    # crash, 8 the lead's echo.
    for v, i, q in ((0, GUITAR, 0), (1, GUITAR, 3), (2, CHUNK, 8), (3, CHUNK, 10), (4, BASS, 9),
                    (5, KICK, 0), (6, SNARE, 2), (7, CRASH, 4), (8, GUITAR, 13)):
        c.load(v, i, q)
    level = {0: 0, 1: 3, 2: 8, 3: 10, 8: 13}
    late = 0.21
    kick_at, sounding = -9.0, {}
    ticks, done = int(5.0 / TICK), 0
    for k in range(ticks):
        t = k * TICK
        here = lambda x: x <= t + 1e-9 < x + TICK
        for at, long in GO:
            if here(at * STEP):
                for v in (0, 1, 2, 3):
                    c.off(v)
                    sounding[v] = at
            if here((at + long) * STEP):
                for v in (0, 1, 2, 3):
                    c.off(v)
                    sounding.pop(v, None)
            if here(at * STEP + late):
                c.off(8)
                sounding[8] = at
            if here((at + long) * STEP + late + (0.25 if at in (0, LAST) else 0)):
                c.off(8)
                sounding.pop(8, None)
        # The dive fades; its echo longer.
        s = t - LAST * STEP
        for v, at in sounding.items():
            by = late if v == 8 else 0
            semi = bend(t - by)
            hz = {0: NOTE, 1: NOTE * 1.0045, 2: NOTE / 2, 3: NOTE * 0.7492, 8: NOTE * 0.998}[v] * 2 ** (semi / 12)
            c.pitch(v, hz)
            gone = max(0, s - by - 1.0)
            c.quiet(v, level[v] + int(gone * (30 if v != 8 else 24)))
        # Bass and drums drive under it until the dive.
        n = round(t / STEP)
        if abs(t - n * STEP) < TICK / 2 and n < LAST + 5:
            c.off(4)
            c.pitch(4, NOTE / (4 if n % 4 in (0, 3) or n >= 12 else 8))
            if n in (0, 4, 7, 8, 12, 14, 16, 18):
                c.off(5)
                kick_at = t
            if n in (4, 12, 14, 16):
                c.load(6, SNARE, 1)
                c.off(6)
                c.pitch(6, 210)
            elif n < LAST and n % 2 == 0 and n:
                c.load(6, HAT, 8)
                c.off(6)
                c.pitch(6, 700)
            if n in (0, 18):
                c.off(7)
                c.pitch(7, 530)
        if n >= LAST + 5:
            c.off(4)
        if t - kick_at < 0.12:
            c.pitch(5, 46 + 120 * math.exp(-(t - kick_at) * 38))
        c.run(int((k + 1) * TICK * RATE) - done)
        done = int((k + 1) * TICK * RATE)
    c.save(path)


# The match's bell: the original's (a B at 1989 Hz, a second one a little above
# that shimmers against it, partials about 650 Hz to each side, a short ping).
BELL = ((0x01, 0x25, 0xF2, 0xF4, 0), (0x03, 0x00, 0xF2, 0xF4, 0), 0x02)
PING = ((0x05, 0x1C, 0xF6, 0x06, 0), (0x07, 0x08, 0xF6, 0x06, 0), 0x00)


def bell(path):
    """The ding of a match's end and its echo, nothing else (owner): 0.32
    seconds apart, each a little over half as loud."""
    c = Card()
    done = 0
    parts = ((BELL, 1989 / 3, 0), (BELL, 2143 / 3, 10), (PING, 6277 / 7, 8))
    for k in range(int(4.6 / TICK)):
        t = k * TICK
        for n in range(8):
            if n * 0.32 <= t + 1e-9 < n * 0.32 + TICK:
                # The first rings out on its own voices; the echoes take turns.
                first = 0 if n == 0 else 3 if n % 2 else 6
                for v, (instrument, hz, quiet) in enumerate(parts, first):
                    c.off(v)
                    c.load(v, instrument, quiet + 7 * n)
                    c.pitch(v, hz)
        c.run(int((k + 1) * TICK * RATE) - done)
        done = int((k + 1) * TICK * RATE)
    c.save(path)


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "assets/sounds/kwgo.wav")
