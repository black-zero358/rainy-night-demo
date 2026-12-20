"""Cut scans at their real contour and curl in three dimensions before instancing."""

from functools import lru_cache
from zipfile import ZipFile

import cv2 as cv
import numpy as np
from mesh import CACHE, SRC
from scipy.ndimage import distance_transform_edt
from scipy.spatial import Delaunay

# Stem points along +Z. Ranges: ochre, chartreuse, russet, red, maple, live.
SPECIES = [
    (7, 0),
    (7, 1),
    (7, 2),
    (7, 4),
    (7, 5),
    (9, 0),
    (9, 2),
    (9, 3),
    (11, 0),
    (11, 1),
    (15, 0),
    (15, 2),
    (27, 1),
    (27, 4),
    (24, 0),
    (24, 6),
]
TILE = 512


@lru_cache(None)
def scan(set_id):
    def read(k, grey=False):
        name = next(p for p in z.namelist() if p.endswith("_" + k + ".jpg"))
        a = cv.imdecode(np.frombuffer(z.read(name), "u1"), 0 if grey else 1)
        return a if grey else cv.cvtColor(a, cv.COLOR_BGR2RGB)

    with ZipFile(SRC / f"LeafSet{set_id:03d}.zip") as z:
        rgb, normal, rough = read("Color"), read("NormalGL"), read("Roughness", True)
        opacity = read("Opacity", True)
        count, labels, stats, _ = cv.connectedComponentsWithStats(
            np.uint8(opacity > 120)
        )
        ids = [i for i in range(1, count) if stats[i, 4] > 6000]
        return rgb, normal, rough, labels, stats, ids


def cut(set_id, which, size=TILE):
    color, normal, rough, labels, stats, ids = scan(set_id)
    i = ids[which]
    x, y, w, h, _ = stats[i]
    box = np.s_[y : y + h, x : x + w]
    maps = np.dstack(
        (
            color[box],
            normal[box][:, :, :2],
            rough[box],
            np.uint8(labels[box] == i) * 255,
        )
    )
    if set_id == 7:
        maps = np.rot90(maps).copy()
        maps[:, :, [3, 4]] = np.stack([255 - maps[:, :, 4], maps[:, :, 3]], axis=2)
        w, h = h, w
    # Pad the contour with its own pigment so thin serrations do not bleed black.
    index = distance_transform_edt(
        maps[:, :, 6] == 0, return_distances=False, return_indices=True
    )
    maps[:, :, :6] = maps[tuple(index)][:, :, :6]
    tile = np.dstack(
        [
            cv.resize(a, (size - 16, size - 16), interpolation=cv.INTER_AREA)
            for a in (maps[:, :, :3], maps[:, :, 3:])
        ]
    )
    tile = np.pad(tile, ((8, 8), (8, 8), (0, 0)), mode="edge")
    tile[:8, :, 6] = tile[-8:, :, 6] = tile[:, :8, 6] = tile[:, -8:, 6] = 0
    return tile, w / h


def blades(tile, ratio, slot, rng, detail):
    # Delaunay surface follows the serrated margin, midrib and petiole.
    # Lower LODs retain alpha cutouts and the two sides of the fold.
    mask = np.uint8(cv.resize(tile[:, :, 6], (256, 256)) > 100)
    if detail == 0:
        contour = max(
            cv.findContours(mask, cv.RETR_EXTERNAL, cv.CHAIN_APPROX_NONE)[0],
            key=cv.contourArea,
        )
        outline = cv.approxPolyDP(contour, 1.5, True).reshape(-1, 2)
        centre = np.c_[np.full(17, 128), np.arange(13, 241, 14)]
        interior = np.int32(np.mgrid[18:247:21, 17:241:22].reshape(2, -1).T)
        p = np.vstack((interior, centre))
        p = p[mask[p[:, 1], p[:, 0]] == 1]
        points = np.unique(np.vstack((outline, p)), axis=0)
        points = np.float32(points)
        # One texel outside the scan to avoid a cropped edge.
        points += np.sign(points - 128) * 1.7
        f = Delaunay(points).simplices
        c = points[f].mean(1).astype(int)
        keep = cv.dilate(mask, np.ones((7, 7), "u1"))
        f = f[keep[c[:, 1], c[:, 0]] > 0]
    else:
        points = np.float32(
            np.mgrid[0:257:128, 0 : 257 : (64 if detail == 1 else 128)].reshape(2, -1).T
        )
        f = Delaunay(points).simplices
    a, b, c, d = rng.uniform([-0.14, 0.002, -0.105, -0.033], [0.09, 0.095, 0.105, 0.10])

    def surface(u, v):
        x = (u - 0.5) * ratio
        z = v - 0.5
        r = (u - 0.5) * 2.0
        # A pronounced central rib and shallow, non-symmetric cup.
        y = (
            a * (1.0 - 4 * z * z)
            + b * (0.62 * np.abs(r) + 0.38 * r * r)
            + c * r * z
            + d * np.maximum(0.0, 1.0 - 3.2 * v) ** 2
        )
        y += 0.009 * np.sin(v * 17.0 + slot) * r * r + 0.003 * np.sin(
            u * 23.0 + v * 11.0
        )
        return np.stack((x, y, z), 1)

    uv = points / 256
    u, v = uv.T
    pos = surface(u, v)
    # Compute the support plane only from the visible part of the blade.
    py, px = np.where(mask[::3, ::3])
    pos[:, 1] -= surface(px * 3.0 / 256, py * 3.0 / 256)[:, 1].min()
    du = surface(u + 0.015, v) - surface(u - 0.015, v)
    dv = surface(u, v + 0.015) - surface(u, v - 0.015)
    n = np.cross(dv, du)
    n /= np.linalg.norm(n, axis=1, keepdims=True)
    return np.hstack([pos, n, (uv + [slot % 2, (slot // 2) % 2]) * 0.5]), f[:, ::-1]


def atlas(emit):
    result = np.zeros((2048, 2048, 7), "u1")
    for slot, (set_id, idx) in enumerate(SPECIES):
        tile, ratio = cut(set_id, idx)
        x, y = (
            (slot % 2 + 2 * ((slot // 4) % 2)) * TILE,
            (slot // 2 % 2 + 2 * (slot // 8)) * TILE,
        )
        result[y : y + TILE, x : x + TILE] = tile
        for level in range(3):
            mesh = blades(tile, ratio, slot, np.random.default_rng(415 + slot), level)
            emit(f"leaf{slot}_{level}", *mesh)
            if level == 0:
                droplets(*mesh, slot, emit)
    if CACHE.exists():
        cv.imwrite(str(CACHE / "palette.png"), result[:, :, [2, 1, 0, 6]])
    return [
        (m[:, :, :3], m[:, :, 3:6], m[:, :, 6])
        for i in range(4)
        for m in [
            result[
                i // 2 * 1024 : i // 2 * 1024 + 1024, i % 2 * 1024 : i % 2 * 1024 + 1024
            ]
        ]
    ]


def droplets(v, f, slot, emit):
    # Spherical caps placed barycentrically on the actual curved surface.
    # UVs follow the host blade, allowing the shader to refract its venation.
    rng = np.random.default_rng(1052 + slot)
    tris = v[f]
    e1, e2 = tris[:, 1, :3] - tris[:, 0, :3], tris[:, 2, :3] - tris[:, 0, :3]
    areas = np.linalg.norm(np.cross(e1, e2), axis=1)
    verts = []
    indices = []
    for k, i in enumerate(rng.choice(len(f), size=13, p=areas / areas.sum())):
        tri = tris[i]
        sample = rng.dirichlet([2, 2, 2]) @ tri
        r = rng.uniform(0.004, 0.012) if k > 2 else rng.uniform(0.013, 0.023)
        n = np.cross(e1[i], e2[i])
        n /= np.linalg.norm(n)
        if n[1] < 0:
            n = -n
        x = np.cross(n, [0, 0, 1])
        x /= np.linalg.norm(x)
        z = np.cross(x, n)
        steps = 8 if k < 3 else 5
        start = len(verts)
        verts.append(np.r_[sample[:3] + r * n * 0.76, n, sample[6:]])
        for j, (span, height, slope) in enumerate(
            [(0.72, 0.534, 0.75), (1.0, -0.09, 1.48)]
        ):
            for h in range(steps):
                alpha = h * np.pi * 2 / steps
                tangent = x * np.sin(alpha) + z * np.cos(alpha)
                pos = sample[:3] + r * (height * n + span * tangent)
                normal = n * np.cos(slope) + tangent * np.sin(slope)
                uv = sample[6:] + tangent[[0, 2]] * r * span * 0.48
                verts.append(np.r_[pos, normal, uv])
                a = start + 1 + steps * j + h
                b = start + 1 + steps * j + (h + 1) % steps
                if j == 0:
                    indices.append([a, b, start])
                else:
                    indices.extend([[a, b, a - steps], [b, b - steps, a - steps]])
    emit(f"dew{slot}", np.array(verts), np.int32(indices))
