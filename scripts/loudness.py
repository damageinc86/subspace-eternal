"""How loud a sound is to the ear, and bringing ours up to the original's.

The green's pickup (`prize.wa2`) is the measure (owner, 2026-12-30: ours were all
lower, "so it is jarring"): -12 here, as its guns and explosions about are.
"""
import numpy as np

PRIZE = -12.0


def loudness(x, rate):
    """The loudest tenth of a second in dB, weighted as ears hear (A curve)."""
    n = 2 * len(x) + rate
    f2 = np.fft.rfftfreq(n, 1 / rate) ** 2
    a = 1.2589 * 12194**2 * f2**2 / ((f2 + 20.6**2) * np.sqrt((f2 + 107.7**2) * (f2 + 737.9**2)) * (f2 + 12194**2))
    y = np.fft.irfft(np.fft.rfft(x, n) * a, n)[: len(x) + rate // 2] ** 2
    c, w = np.concatenate([[0], np.cumsum(y)]), rate // 10
    return 10 * np.log10(max((c[w:] - c[:-w]).max() / w, 1e-9))


def limit(x, rate, top=0.97):
    """Hold back what is above `top`, a few thousandths of a second around it,
    so that nothing is cut off."""
    w = int(0.004 * rate)
    high = np.abs(np.concatenate([np.zeros(w), x, np.zeros(w)]))
    most = np.lib.stride_tricks.sliding_window_view(high, 2 * w + 1).max(1)
    hold = np.minimum(1, top / np.maximum(most, 1e-9))
    bell = np.hanning(2 * w + 1)
    hold = np.convolve(np.concatenate([np.full(w, hold[0]), hold, np.full(w, hold[-1])]), bell / bell.sum(), "valid")
    return np.clip(x * hold, -top, top)


def level(x, rate, target=PRIZE):
    """`x` (at most 1) as loud as `target`."""
    gain = 0.0
    for _ in range(12):
        y = limit(x * 10 ** (gain / 20), rate)
        gain += target - loudness(y, rate)
    return y
