"""Measure the camera against static detail on the pavement, excluding the traffic."""
from pathlib import Path
import argparse
import subprocess
import numpy as np
import cv2 as cv

WORK = Path('.work')
ASSETS = Path('assets')
W, H = 1920, 1080
ANCHOR = 112
NIGHT = 326
FPS = 29.929
cv.setNumThreads(4)


def frames(path):
    video = cv.VideoCapture(str(path))
    if not video.isOpened():
        raise RuntimeError(f'Cannot decode {path}')
    for n in range(int(video.get(cv.CAP_PROP_FRAME_COUNT))):
        ok, bgr = video.read()
        if not ok:
            raise RuntimeError(f'Incomplete video at frame {n}')
        yield n, bgr
    video.release()


def structure(bgr):
    y = cv.cvtColor(bgr, cv.COLOR_BGR2GRAY)
    log = cv.LUT(y, (np.log(np.arange(256) + 6) * 40).astype(np.uint8))
    return cv.addWeighted(log, 3.6, cv.blur(log, (19, 19)), -3.6, 128)


class Anchor:
    def __init__(self, frame, dark=False):
        self.im = structure(frame)
        mask = np.full_like(self.im, 255)
        mask[:285, 1020:] = 0
        mask[0:130, 1550:1670] = 255
        mask[275:410, 1200:] = 0
        mask[410:640, 1520:] = 0
        if dark:
            mask[:200, 250:980] = 0
            mask[:240, 1280:] = 255
        pts = cv.goodFeaturesToTrack(self.im, 720, .008, 18, mask=mask, blockSize=7)
        self.points = pts.reshape(-1, 2)
        self.last = np.eye(2, 3, dtype=np.float32)

    def match(self, bgr):
        target = structure(bgr)
        guess = cv.transform(self.points[:, None, :], self.last).reshape(-1, 2)
        xy, st, err = cv.calcOpticalFlowPyrLK(
            self.im, target, self.points, guess, winSize=(29, 29),
            maxLevel=3, criteria=(3, 18, .02), flags=cv.OPTFLOW_USE_INITIAL_FLOW)
        ok = (st.ravel() == 1) & (err.ravel() < 65)
        mat, good = cv.estimateAffine2D(
            self.points[ok], xy[ok], ransacReprojThreshold=2.6,
            maxIters=500, confidence=.995, refineIters=12)
        score = 0 if mat is None else int(good.sum())
        if score < 20 or abs(1 - np.linalg.det(mat[:, :2])) > .04:
            return self.last.copy(), 0
        self.last = mat.astype(np.float32)
        return self.last.copy(), score


def track(path):
    ref = {n: f for n, f in frames(path) if n in [ANCHOR, NIGHT]}
    a, b = Anchor(ref[ANCHOR]), Anchor(ref[NIGHT], True)
    a.last[:, 2] = [6, -58]
    track = []
    link = []
    # Daylight and shadowed parts need independent multiscale registration.
    for n, frame in frames(path):
        if n < 249:
            m, score = a.match(frame)
        else:
            m, score = b.match(frame)
        if 235 <= n < 249:
            dark_mat, _ = b.match(frame)
            link.append((np.linalg.inv(np.vstack([dark_mat, [0, 0, 1]])) @
                         np.vstack([m, [0, 0, 1]]))[:2])
        if n % 15 == 0 or score < 40:
            print(n, score, np.round(m.ravel(), 3), flush=True)
        track.append(m)
    cross = np.vstack([np.median(link, axis=0), [0, 0, 1]])
    for n in range(249, len(track)):
        track[n] = track[n] @ cross
    np.save(WORK / 'registration.npy', track)


def stabilized(frame, mat):
    return cv.warpAffine(frame, mat, (W, H), flags=cv.INTER_CUBIC | cv.WARP_INVERSE_MAP,
                         borderMode=cv.BORDER_REFLECT_101)


def sample_crops(path, track):
    screen = []
    for n, frame in frames(path):
        if n > 222:
            break
        if n % 6 != 0:
            continue
        reg = stabilized(frame, track[n])
        road = reg[:445, 1000:]
        for x in range(0, 920, 100):
            cv.putText(road, str(x+1000), (x+2, 22), 0, .55, (150, 180, 0))
            cv.line(road, (x, 0), (x, 410), (100, 70, 20), 1, cv.LINE_AA)
        for y in range(50, 380, 50):
            cv.line(road, (0, y), (920, y), (100, 70, 20), 1, cv.LINE_AA)
        cv.putText(road, f'{n} {n/FPS:.2f}', (18, 388), 0, 1, (80, 200, 240), 2)
        screen.append(cv.resize(road, (552, 267), interpolation=cv.INTER_AREA))
    while len(screen) % 12:
        screen.append(np.zeros_like(screen[-1]))
    for i in range(0, len(screen), 12):
        cv.imwrite(str(WORK / f'road{i//12}.jpg'), np.vstack(
            [np.hstack(screen[j:j+3]) for j in range(i, i+12, 3)]))


def sound(path):
    # Keep the recording's clock and stereo field. The next 6400 samples after
    # 20 s wrap into the start of the loop using a constant-power crossfade.
    sr = 48000
    data = subprocess.check_output([
        'ffmpeg', '-nostdin', '-loglevel', 'error', '-i', str(path), '-map', '0:a:0',
        '-ac', '2', '-ar', str(sr), '-f', 'f32le', '-'])
    a = np.frombuffer(data, '<f4').reshape(-1, 2).copy()
    end = 20 * sr
    assert len(a) >= end + 6400
    count = 6400
    theta = np.linspace(0, np.pi/2, count)[:, None]
    a[:count] = a[end:end+count]*np.cos(theta) + a[:count]*np.sin(theta)
    print('Audio peak', np.max(np.abs(a[:end])))
    # Raw interleaved PCM; embedded in both targets using the same decoder.
    np.clip(np.rint(a[:end]*32768), -32768, 32767).astype('<i2').tofile(ASSETS / 'street.pcm')


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('source', type=Path)
    p.add_argument('--diagnostics', action='store_true')
    args = p.parse_args()
    WORK.mkdir(exist_ok=True)
    ASSETS.mkdir(exist_ok=True)
    sound(args.source)
    track(args.source)
    if args.diagnostics:
        sample_crops(args.source, np.load(WORK / 'registration.npy'))
