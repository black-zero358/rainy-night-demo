"""Separate stereo rain bed and two mono, emitter-local tire/engine loops."""

import subprocess

import numpy as np
from mesh import OUT, SRC
from scipy.signal import butter, sosfilt

RATE = 48000
rng = np.random.default_rng(912)


def level(a, db):
    return a * (10 ** (db / 20) / np.sqrt(np.mean(a * a)))


def band(a, f):
    return sosfilt(butter(3, f, btype="bandpass", fs=RATE, output="sos"), a, axis=0)


def loop(a, n):
    overlap = len(a) - n
    u = np.arange(overlap) / overlap * np.pi * 0.5
    if a.ndim == 2:
        u = u[:, None]
    b = a[:n].copy()
    b[:overlap] = b[:overlap] * np.sin(u) + a[n:] * np.cos(u)
    return b


def rain(name, sec, lo, hi):
    raw = subprocess.check_output(
        [
            "ffmpeg",
            "-loglevel",
            "error",
            "-i",
            str(SRC / (name + "-take.mp3")),
            "-ss",
            str(sec),
            "-t",
            "22",
            "-ac",
            "2",
            "-ar",
            str(RATE),
            "-f",
            "f32le",
            "pipe:1",
        ]
    )
    audio = np.frombuffer(raw, "<f4").reshape(-1, 2)
    assert len(audio) == RATE * 22
    return loop(band(audio, [lo, hi]), 20 * RATE)


def wheel(i):
    t = np.arange(5 * RATE) / RATE
    rumble = band(rng.normal(size=len(t)), [88, 350])
    spray = band(rng.normal(size=len(t)), [600, 7100])
    swash = band(rng.normal(size=len(t)), [280, 2600])
    motor = (
        (46 + i * 7) * t
        + 0.19 * np.sin(2 * np.pi * t * 0.5)
        + 0.034 * np.sin(2 * np.pi * t * 2.25)
    )
    harmonics = sum(
        np.cos(2 * np.pi * motor * h + 0.5 * h) * v
        for h, v in [(1, 0.75), (2, 1), (3, 0.56), (4, 0.36), (6, 0.14), (8, 0.07)]
    )
    y = level(rumble, -22) + level(harmonics, -26)
    envelope = 1 + 0.12 * np.sin(2 * np.pi * t * 3.75) + 0.19 * np.sin(2 * np.pi * t)
    for k in range(5):
        d = t - rng.uniform(0.05, 4.8)
        envelope += rng.uniform(0.3, 1.05) * np.exp(
            -np.square(d / rng.uniform(0.04, 0.12))
        )
    return loop(y + (level(spray, -25) + level(swash, -20)) * envelope, 4 * RATE)


def save(x, name):
    print(name, np.max(np.abs(x)))
    np.int16(np.tanh(x) * 32767).astype("<i2").tofile(OUT / (name + ".pcm"))


if __name__ == "__main__":
    background = level(rain("rain", 4, 110, 12600), -30) + level(
        rain("drip", 6, 65, 12200), -25
    )
    save(background, "rain")
    save(np.stack([wheel(0), wheel(1)], axis=1), "traffic")
