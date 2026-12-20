"""Foliage LODs anchored to the scanned tree's crown; draw curved compound
sprays instead of millions of individual twigs beyond arm's reach."""

import cv2 as cv
import numpy as np
from leaves import cut
from mesh import simplify
from scipy.ndimage import distance_transform_edt


def sprays():
    rng = np.random.default_rng(507)
    layers = np.zeros((1024, 1024, 7), "u1")
    scans = [
        cut(k, i, 256)[0]
        for k, i in ((9, 0), (9, 4), (24, 1), (24, 6), (7, 0), (15, 2))
    ]
    for slot in range(4):
        x = slot % 2 * 512
        y = slot // 2 * 512
        patch = np.zeros((512, 512, 7), "u1")
        path = np.int32(
            [[256 + 21 * np.sin(i * 0.39 + slot), 490 - i * 38] for i in range(10)]
        )
        for j in range(9):
            p, q = path[j : j + 2]
            for k, color in enumerate(((73, 62, 31), (128, 128, 157), (255, 255, 255))):
                m = patch[:, :, 3 * k : 3 * k + 3].copy()
                cv.line(m, tuple(p), tuple(q), color, max(1, 6 - j // 2))
                patch[:, :, 3 * k : 3 * k + 3] = m
        for j in range(1, 10):
            angle = (
                (-1 if j % 2 == 1 else 1)
                * rng.uniform(39, 82)
                * (0.0 if j == 9 else 1.0)
            )
            stem = path[j] + rng.uniform(-3, 3, 2)
            size = rng.uniform(0.52, 0.76) * (1.0 - j * 0.016)
            matrix = cv.getRotationMatrix2D((128, 244), angle, size)
            matrix[:, 0] *= 0.68
            matrix[:, 2] = stem - matrix[:, :2] @ [128, 244]
            src = scans[j % 4 if rng.random() > 0.09 else 4]
            a = cv.warpAffine(src[:, :, :3], matrix, (512, 512))
            b = cv.warpAffine(src[:, :, 3:], matrix, (512, 512))
            xy = np.float32(b[:, :, :2]) - 128
            # Rotate the tangent normal with the leaf.
            c, s = np.cos(np.radians(angle)), np.sin(np.radians(angle))
            b[:, :, :2] = np.uint8(
                np.clip(128 + xy @ np.array([[c, s], [-s, c]]), 0, 255)
            )
            mask = b[:, :, 3] > 100
            patch[mask, :3] = np.uint8(a[mask] * rng.uniform(0.6, 1.0))
            patch[mask, 3:] = b[mask]
        index = distance_transform_edt(
            patch[:, :, 6] < 100, return_distances=False, return_indices=True
        )
        patch[:, :, :6] = patch[tuple(index)][:, :, :6]
        layers[y : y + 512, x : x + 512] = patch
    return layers[:, :, :3], layers[:, :, 3:6], layers[:, :, 6]


def trees(tree, emit):
    def straighten(v):
        # The imported sapling leans out over a metre. Train the lower stem
        # upright along the pavement, but keep the forks and asymmetric crown.
        h = v[:, 1]
        v[:, 0] -= np.interp(h, [0, 0.5, 1, 1.6, 2.6], [0, 0.048, 0.108, 0.19, 0.23])
        v[:, 2] -= np.interp(h, [0, 0.5, 1, 1.6, 2.6], [0, -0.028, 0.068, 0.18, 0.45])
        v[:, [0, 2]] *= (1.0 + 0.39 * np.exp(-h * 6.0))[:, None]
        return v

    for sub, name, counts in (
        (2, "bole", [15500, 3200, 670]),
        (0, "branch", [12400, 2500, 580]),
    ):
        v, tri = tree.part(0, sub)
        v = straighten(v)
        if name == "bole":
            lower = tri[v[tri, 1].min(1) < 1.85]
            emit("trunk", *simplify(v, lower, 250))
        for j, count in enumerate(counts):
            emit(name + str(j), *simplify(v, tri, count))
    v, _ = tree.part(0, 1)
    p = straighten(v[::17].copy())[:, :3]
    rng = np.random.default_rng(719)
    p = rng.permutation(p)
    for level, (spacing, w, maximum) in enumerate(
        [(0.111, 0.327, 3700), (0.185, 0.479, 1210), (0.35, 0.82, 335)]
    ):
        _, ids = np.unique(np.floor(p / spacing), axis=0, return_index=True)
        loc = p[rng.permutation(ids)[:maximum]]
        n = len(loc)
        rad = loc - np.array([0.01, 3.14, 0.31])
        normal = rad * 0.43 + rng.normal(0, 0.43, (n, 3))
        normal[:, 1] = np.abs(normal[:, 1]) + 0.06
        normal /= np.linalg.norm(normal, axis=1, keepdims=True)
        side = np.cross(normal, rng.normal(size=(n, 3)))
        side /= np.linalg.norm(side, axis=1, keepdims=True)
        width = (w * rng.uniform(0.78, 1.26, n))[:, None]
        delta = np.cross(side, normal) * width
        # Convex fold with varied orientation and a shaded underside.
        uvs = np.array([[0, 0], [0, 1], [1, 1], [1, 0], [0.5, 0.46]])
        t = np.array([[0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]])
        if level > 0:
            uvs, t = uvs[:4], np.array([[0, 1, 2], [0, 2, 3]])
        shift = rng.integers(0, 2, (n, 1, 2))
        uv = (uvs[None] * 0.994 + 0.003 + shift) * 0.5
        pos = (
            loc[:, None]
            + side[:, None] * width[:, None] * 0.84 * (uvs[None, :, 0:1] - 0.5)
            + delta[:, None] * (uvs[None, :, 1:2] - 0.5)
        )
        if level == 0:
            pos[:, 4] += normal * width * 0.21
        norm = np.broadcast_to(normal[:, None], pos.shape)
        verts = np.concatenate([pos, norm, uv], 2).reshape(-1, 8)
        tri = (np.arange(n)[:, None, None] * len(uvs) + t).reshape(-1, 3)
        emit("crown" + str(level), verts, tri)
