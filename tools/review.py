"""Compare a 1080p60 export against this project's source recording."""
import argparse
import json
from pathlib import Path
import subprocess

import cv2 as cv
import numpy as np


def stream_info(path):
    result = subprocess.check_output([
        'ffprobe', '-v', 'error', '-show_streams', '-of', 'json', str(path)])
    return {s['codec_type']: s for s in json.loads(result)['streams']}


def sound(path):
    raw = subprocess.check_output([
        'ffmpeg', '-nostdin', '-v', 'error', '-i', str(path), '-map', '0:a:0',
        '-ar', '48000', '-ac', '2', '-f', 'f32le', '-'])
    return np.frombuffer(raw, '<f4').reshape(-1, 2)


def inspect(path):
    # Reduce each frame to a 384x216 linear-area thumbnail. Keep a single
    # previous frame in memory, reporting exposure changes, not image similarity.
    video = cv.VideoCapture(str(path))
    if not video.isOpened():
        raise RuntimeError(f'Cannot open {path}')
    fps = video.get(cv.CAP_PROP_FPS)
    means = []
    changes = []
    first = prev = None
    while True:
        ok, pic = video.read()
        if not ok:
            break
        small = cv.resize(pic, (384, 216), interpolation=cv.INTER_AREA)
        y = cv.cvtColor(small, cv.COLOR_BGR2GRAY)
        means.append(y.mean())
        if prev is None:
            first = y
        else:
            changes.append(cv.absdiff(y, prev).mean())
        prev = y
    video.release()
    if first is None:
        raise RuntimeError(f'Empty recording: {path}')
    seam = cv.absdiff(first, prev).mean()
    return np.arange(len(means))/fps, np.array(means), np.array(changes), seam


def verify(source, preview):
    info = stream_info(preview)
    v, a = info['video'], info['audio']
    assert (v['width'], v['height'], v['r_frame_rate']) == (1920, 1080, '60/1')
    assert (a['channels'], a['sample_rate']) == (2, '48000')
    assert float(v['duration']) == float(a['duration']) == 20.
    pcm = np.fromfile('assets/street.pcm', '<i2').reshape(-1, 2).astype(float)/32768.
    raw, audio = sound(source), sound(preview)
    assert len(pcm) == 48000*20
    # Allow the constant-power loop splice at the beginning and 1/2 LSB
    # rounding elsewhere. AAC decoders may return a padded last frame.
    assert np.abs(pcm[6400:]-raw[6400:len(pcm)]).max() <= 1./65536
    assert np.max(np.abs(pcm[0]-raw[len(pcm)])) <= 1./65536
    corr = np.diag(np.corrcoef(audio[:len(pcm)].T, pcm.T)[:2, 2:])
    assert np.min(corr) > .98, 'Unexpected audio shift or stereo downmix'
    t0, y0, _, _ = inspect(source)
    t1, y1, motion, seam = inspect(preview)
    assert len(t1) == 1200 and len(t0) == 600
    ref = np.interp(t1, t0, y0)
    interval = t1 < 8.
    error = np.abs(ref[interval]-y1[interval]).mean()
    assert error < 5 and motion.max() < 5 and seam < 2.
    assert np.max(y1[(t1 > 9.5) & (t1 < 17.)]) < 9
    print(f'{len(t1)} video frames, {len(pcm)} stereo sample frames')
    print(f'First 8 s, mean absolute difference of frame-average luma: {error:.3f} on 0..255')
    print(f'Mean luma difference across the loop: {seam:.3f}, largest inter-frame difference: {motion.max():.3f}')
    print(f'Preview AAC vs. original loop PCM, L/R correlation: {corr[0]:.5f} {corr[1]:.5f}')


def compare(source, preview, output):
    font = "fontfile='C\\:/Windows/Fonts/msyh.ttc'"
    label = f'drawtext={font}:fontsize=22:fontcolor=white:x=40:y=34:box=1:boxcolor=black@0.53:boxborderw=11:text='
    panels = (
        '[0:v]setpts=PTS-STARTPTS,fps=60,scale=1280:720:flags=lanczos,setsar=1,' +
        label + "'参考视频'[left];" +
        '[1:v]setpts=PTS-STARTPTS,scale=1280:720:flags=lanczos,setsar=1,' +
        label + "'实时渲染'[right];" +
        '[left][right]hstack=inputs=2:shortest=1,' +
        'drawbox=x=1279:y=0:w=2:h=ih:color=white@0.20:t=fill,format=yuv420p[out]'
    )
    subprocess.run([
        'ffmpeg', '-nostdin', '-v', 'error', '-n', '-i', str(source), '-i', str(preview),
        '-filter_complex', panels, '-map', '[out]', '-map', '1:a:0', '-map_metadata', '-1',
        '-t', '20', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-colorspace', 'bt709',
        '-c:v', 'libx264', '-crf', '16', '-preset', 'fast', '-threads', '6',
        '-c:a', 'copy', '-movflags', '+faststart', str(output)], check=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path)
    parser.add_argument('--preview', type=Path, default=Path('dist/RainyNight-preview.mp4'))
    parser.add_argument('--compare', type=Path)
    parser.add_argument('--only-compare', action='store_true')
    args = parser.parse_args()
    if not args.only_compare:
        verify(args.source, args.preview)
    if args.compare:
        compare(args.source, args.preview, args.compare)
