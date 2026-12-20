"""Compare neutral highlights in capture directories without shipping video frames.

Each directory contains the same 1080p, camera 1 PNG timestamps. For a private
reference clip pass the video in place of a directory. FFmpeg returns single
frames via stdout, without writing extracted media to the repository.
"""

import argparse
import subprocess
from pathlib import Path

import cv2 as cv
import numpy as np

TIMES = (0.33, 1.40, 2.45, 3.32, 3.76, 4.23, 4.67, 5.26, 5.81, 6.47, 7.12)


def read(src, sec):
    if src.is_dir():
        raw = (src / f"{sec:05.2f}.png").read_bytes()
    else:
        raw = subprocess.check_output(
            [
                "ffmpeg",
                "-v",
                "error",
                "-nostdin",
                "-ss",
                f"{sec:.2f}",
                "-i",
                str(src),
                "-frames:v",
                "1",
                "-pix_fmt",
                "rgb24",
                "-f",
                "image2pipe",
                "-c:v",
                "png",
                "-",
            ]
        )
    frame = cv.imdecode(np.frombuffer(raw, np.uint8), cv.IMREAD_COLOR)
    if frame is None or frame.shape[:2] != (1080, 1920):
        raise ValueError(f"Expected 1920 x 1080 at {sec:.2f} in {src}")
    return cv.resize(frame, (960, 540), interpolation=cv.INTER_AREA)


def highlights(frame):
    # Fixed camera window. Includes foliage and fog, not just bare pavers.
    rgb = frame[211:464, 269:749, ::-1].astype(np.float32)
    y = rgb @ np.float32([0.2126, 0.7152, 0.0722])
    neutral = rgb.min(axis=2) > 0.67 * rgb.max(axis=2)
    return np.mean(neutral & (y > 139)) * 100


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "sources", type=Path, nargs="+", help="Frame directory or video"
    )
    args = parser.parse_args()
    print("Time", *(src.name for src in args.sources), sep=" | ")
    rows = []
    for t in TIMES:
        values = [highlights(read(src, t)) for src in args.sources]
        rows.append(values)
        print(f"{t:05.2f}", *(f"{v:.2f}%" for v in values), sep=" | ")
    print("Mean", *(f"{v:.2f}%" for v in np.mean(rows, axis=0)), sep=" | ")


if __name__ == "__main__":
    main()
