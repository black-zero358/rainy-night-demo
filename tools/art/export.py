"""Package the live scene at 4.28s as glTF 2.0 with instanced, editable PBR meshes.

Run the Rust layout example first. Nothing here depends on the rendering GPU.
"""

from __future__ import annotations

import io
import json
import struct
from collections import defaultdict

import numpy as np
from mesh import CACHE, OUT, ROOT
from PIL import Image
from scipy.spatial.transform import Rotation

SHAPE = np.dtype([("p", "<f4", 3), ("n", "i1", 4), ("uv", "<f4", 2)])
OBJECT = np.dtype(
    [
        ("ids", "<u4", 3),
        ("pose", "<f4", 4),
        ("size", "<f4", 4),
        ("tint", "<f4", 4),
        ("effect", "<f4", 4),
    ]
)
NAMES = [
    "Street furniture",
    "Paving",
    "Asphalt",
    "Earth",
    "Kerb",
    "Bark",
    "Fallen leaves",
    "Canopy",
    "Grass",
    "Steel",
    "Vehicles",
    "Reserved",
    "Windows",
    "Lamps",
    "Reserved",
    "Reserved",
    "Concrete",
    "Reflectors",
    "Storm drains",
    "Dew",
    "Standing water",
]


def layout():
    with (CACHE / "layout.bin").open("rb") as stream:
        tag, nv, ni, ns, no = struct.unpack("<4s4I", stream.read(20))
        assert tag == b"V2EX"
        v = np.fromfile(stream, SHAPE, nv)
        faces = np.fromfile(stream, "<u4", ni)
        shapes = {}
        for _ in range(ns):
            name, start, end = struct.unpack("<24s2I", stream.read(32))
            ids, f = np.unique(faces[start:end], return_inverse=True)
            normals = v["n"][ids, :3].astype("f4")
            normals /= np.maximum(np.linalg.norm(normals, axis=1, keepdims=True), 0.01)
            normals[~normals.any(axis=1)] = [0, 1, 0]
            f = f.reshape(-1, 3)
            p = v["p"][ids]
            # The engine accepts double-sided surface geometry. Orient front
            # faces explicitly for DCC packages using conventional CCW winding.
            a, b, c = p[f].transpose(1, 0, 2)
            flip = (np.cross(b - a, c - a) * normals[f].sum(axis=1)).sum(axis=1) < 0
            f[flip] = f[flip, ::-1]
            shapes[name.rstrip(b"\0").decode()] = (p, normals, v["uv"][ids], f)
        objects = np.fromfile(stream, OBJECT, no)
        cameras = np.fromfile(stream, "<f4", 6 * 13).reshape(6, 13)
        assert stream.read() == b""
        return shapes, objects, cameras


def surfaces():
    with (OUT / "avenue.rn2").open("rb") as f:
        tag, n, _ = struct.unpack("<4sII", f.read(12))
        assert tag == b"RN2\0"
        data = []
        for _ in range(n):
            images = []
            for _ in range(3):
                size = struct.unpack("<I", f.read(4))[0]
                images.append(f.read(size))
            data.append(images)
        return data


def encode(im, fmt="JPEG"):
    buf = io.BytesIO()
    im.save(buf, fmt, quality=93, subsampling=0)
    return buf.getvalue()


def tangents(pos, n, uv, tri):
    """Area-weighted tangent frame with a stable fallback on UV seams."""
    p = np.asarray(pos, dtype=float)
    i, j, k = tri.T
    e = p[j] - p[i]
    f = p[k] - p[i]
    s = uv[j] - uv[i]
    t = uv[k] - uv[i]
    d = s[:, 0] * t[:, 1] - s[:, 1] * t[:, 0]
    sign = np.sign(d)[:, None]
    dpdu = (t[:, 1:] * e - s[:, 1:] * f) * sign
    dpdv = (s[:, :1] * f - t[:, :1] * e) * sign
    a = np.zeros_like(p)
    b = np.zeros_like(p)
    for ix in [i, j, k]:
        np.add.at(a, ix, dpdu)
        np.add.at(b, ix, dpdv)
    a -= n * (n * a).sum(1, keepdims=True)
    short = np.linalg.norm(a, axis=1) < 1.0e-7
    axes = np.eye(3)[np.argmin(np.abs(n[short]), axis=1)]
    a[short] = np.cross(n[short], axes)
    a /= np.linalg.norm(a, axis=1, keepdims=True)
    w = np.where((np.cross(n, a) * b).sum(1) < 0, -1.0, 1.0)
    return np.column_stack([a, w])


class Package:
    def __init__(self, layers):
        self.layers = layers
        self.layer_cache = {}
        self.material_cache = {}
        self.data = bytearray()
        self.doc = {
            "asset": {
                "version": "2.0",
                "generator": "Rainy Night II / asset exporter",
                "copyright": "Open assets listed in ASSETS.md",
            },
            "scene": 0,
            "scenes": [{"name": "Rainy Night II", "nodes": []}],
            "extensionsUsed": ["EXT_mesh_gpu_instancing", "KHR_lights_punctual"],
            "extensionsRequired": ["EXT_mesh_gpu_instancing"],
            "extensions": {"KHR_lights_punctual": {"lights": []}},
            "accessors": [],
            "bufferViews": [],
            "meshes": [],
            "materials": [],
            "textures": [],
            "images": [],
            "nodes": [],
            "cameras": [],
        }
        self.families = defaultdict(list)
        self.count = 0

    def append(self, group, item):
        array = self.doc[group]
        i = len(array)
        array.append(item)
        return i

    def store(self, blob, **kw):
        self.data.extend(b"\0" * (-len(self.data) % 4))
        record = {
            "buffer": 0,
            "byteOffset": len(self.data),
            "byteLength": len(blob),
            **kw,
        }
        self.data.extend(blob)
        return self.append("bufferViews", record)

    def accessor(self, a, kind="attr", bounds=False):
        index = kind == "idx"
        arr = np.asarray(
            a, dtype=("<u2" if np.max(a) < 65536 else "<u4") if index else "<f4"
        )
        assert np.isfinite(arr).all()
        view = self.store(
            arr.tobytes(),
            **({"target": 34963 if index else 34962} if kind != "transform" else {}),
        )
        info = {
            "bufferView": view,
            "componentType": {"H": 5123, "I": 5125, "f": 5126}[arr.dtype.char],
            "count": int(arr.size if index else len(arr)),
            "type": "SCALAR" if index else "VEC" + str(arr.shape[1]),
        }
        if bounds:
            info.update({"min": arr.min(0).tolist(), "max": arr.max(0).tolist()})
        return self.append("accessors", info)

    def texture(self, data):
        mime = "image/jpeg" if data[:2] == b"\xff\xd8" else "image/png"
        im = self.append("images", {"bufferView": self.store(data), "mimeType": mime})
        return {"index": self.append("textures", {"source": im})}

    def maps(self, layer):
        if layer in self.layer_cache:
            return self.layer_cache[layer]
        color, props, mask = self.layers[layer]
        if layer in (6, 7, 8, 13, 16, 17, 18):
            im = Image.open(io.BytesIO(color)).convert("RGBA")
            im.putalpha(Image.open(io.BytesIO(mask)).convert("L"))
            color = encode(im, "PNG")
        a = np.asarray(Image.open(io.BytesIO(props)))
        normal = a.copy()
        xy = np.float32(a[:, :, :2]) / 127.5 - 1.0
        normal[:, :, 2] = np.uint8(
            127.5 * (1 + np.sqrt(np.maximum(0, 1 - (xy * xy).sum(axis=2))))
        )
        mr = np.empty_like(a)
        mr[:, :, 0] = 255
        mr[:, :, 1] = a[:, :, 2]
        mr[:, :, 2] = 255
        if layer == 12 and mask:
            mr[:, :, 2] = np.asarray(Image.open(io.BytesIO(mask)).convert("L"))
        self.layer_cache[layer] = (
            self.texture(color),
            self.texture(encode(Image.fromarray(normal))),
            self.texture(encode(Image.fromarray(mr))),
        )
        return self.layer_cache[layer]

    def material(self, kind, layer, tint):
        key = (kind, layer, tint)
        if key in self.material_cache:
            return self.material_cache[key]
        pbr = {
            "metallicFactor": 0.0,
            "roughnessFactor": 0.84,
            "baseColorFactor": [*tint, 1.0],
        }
        mat = {
            "name": f"{NAMES[kind]} · {layer:02d} · {len(self.doc['materials']):03d}",
            "pbrMetallicRoughness": pbr,
            "doubleSided": True,
        }
        if kind in (19, 20):
            pbr.update(
                baseColorFactor=[0.63, 0.78, 0.91, 0.32 if kind == 19 else 0.24],
                roughnessFactor=0.074,
            )
            mat["alphaMode"] = "BLEND"
        else:
            base, normal, mr = self.maps(layer)
            pbr.update(baseColorTexture=base, metallicRoughnessTexture=mr)
            mat["normalTexture"] = normal
            if kind in (6, 7, 8):
                mat.update(alphaMode="MASK", alphaCutoff=0.37)
            if kind in (1, 2, 4, 6, 9, 10, 12):
                pbr["roughnessFactor"] = {
                    1: 0.93,
                    2: 0.46,
                    4: 0.61,
                    6: 0.53,
                    9: 0.7,
                    10: 0.75,
                    12: 0.2,
                }[kind]
            if kind in (9, 10, 18):
                pbr["metallicFactor"] = 0.72
            if kind == 13:
                mat["emissiveFactor"] = list(tint)
            if kind == 12:
                mat["emissiveFactor"] = (np.array(tint) * 0.22).tolist()
                pbr["baseColorFactor"] = [0.09, 0.11, 0.13, 1.0]
        self.material_cache[key] = self.append("materials", mat)
        return self.material_cache[key]

    def geometry(self, p, n, uv, tri):
        return {
            "attributes": {
                "POSITION": self.accessor(p, bounds=True),
                "NORMAL": self.accessor(n),
                "TANGENT": self.accessor(tangents(p, n, uv, tri)),
                "TEXCOORD_0": self.accessor(uv),
            },
            "indices": self.accessor(tri, "idx"),
        }

    def mesh(self, name, geo, kind, layer, tint, transforms=None):
        idx = self.append(
            "meshes",
            {
                "name": name,
                "primitives": [dict(geo, material=self.material(kind, layer, tint))],
            },
        )
        node = {"name": name, "mesh": idx}
        if transforms is not None:
            if len(transforms) > 1:
                channels = {
                    k: self.accessor(np.asarray(t), "transform")
                    for k, t in zip(
                        ("TRANSLATION", "ROTATION", "SCALE"), zip(*transforms)
                    )
                }
                node["extensions"] = {
                    "EXT_mesh_gpu_instancing": {"attributes": channels}
                }
            else:
                offset, rotation, scale = transforms[0]
                node.update(
                    translation=list(map(float, offset)),
                    rotation=list(map(float, rotation)),
                    scale=list(map(float, scale)),
                )
        self.count += 1 if transforms is None else len(transforms)
        self.families[NAMES[kind]].append(self.append("nodes", node))

    def optics(self, cameras, cars):
        for name, cam in zip(
            ["Avenue", "Maple", "Puddle", "Cross street", "Reverse", "Overhead"],
            cameras,
        ):
            r, u, f = cam[3:12].reshape(3, 3)
            rotation = (
                Rotation.from_matrix(np.stack([r, u, -f], axis=1)).as_quat().tolist()
            )
            angle = 2 * np.arctan(np.tan(np.radians(float(cam[12]) / 2)) * 9 / 16)
            index = self.append(
                "cameras",
                {
                    "name": name,
                    "type": "perspective",
                    "perspective": {
                        "aspectRatio": 16 / 9,
                        "yfov": float(angle),
                        "znear": 0.021,
                        "zfar": 186.0,
                    },
                },
            )
            self.families["Cameras"].append(
                self.append(
                    "nodes",
                    {
                        "name": name,
                        "camera": index,
                        "translation": cam[:3].tolist(),
                        "rotation": rotation,
                    },
                )
            )
        lights = self.doc["extensions"]["KHR_lights_punctual"]["lights"]
        for k, pos in enumerate(cars):
            for side in [-0.655, 0.655]:
                index = len(lights)
                light = {
                    "type": "spot",
                    "intensity": 850.0,
                    "range": 58.0,
                    "color": [[0.975, 1.0, 0.86], [0.53, 0.658, 1.0]][k],
                    "spot": {"innerConeAngle": 0.145, "outerConeAngle": 0.67},
                }
                lights.append(light)
                node = {
                    "name": f"Headlamp {index + 1}",
                    "extensions": {"KHR_lights_punctual": {"light": index}},
                    "translation": (pos + [side, 0.725, 2.275]).tolist(),
                    "rotation": Rotation.from_euler("yx", [np.pi, 0.06])
                    .as_quat()
                    .tolist(),
                }
                self.families["Lights"].append(self.append("nodes", node))

    def save(self, path):
        for name, children in self.families.items():
            self.doc["scenes"][0]["nodes"].append(
                self.append("nodes", {"name": name, "children": children})
            )
        self.data.extend(b"\x00" * (-len(self.data) % 4))
        self.doc["buffers"] = [{"byteLength": len(self.data)}]
        blob = json.dumps(self.doc, separators=(",", ":"), allow_nan=False).encode()
        blob += b" " * (-len(blob) % 4)
        path.parent.mkdir(exist_ok=True, parents=True)
        with path.open("wb") as f:
            f.write(
                struct.pack(
                    "<4sIII4s",
                    b"glTF",
                    2,
                    28 + len(blob) + len(self.data),
                    len(blob),
                    b"JSON",
                )
            )
            f.write(blob)
            f.write(struct.pack("<I4s", len(self.data), b"BIN\0"))
            f.write(self.data)
        print(
            path.name,
            path.stat().st_size,
            "bytes,",
            len(self.doc["meshes"]),
            "meshes,",
            self.count,
            "instances",
        )


def tint_for(kind, rgb, effect):
    # Standard glTF has no per-instance base colour. Quantise small
    # variations to a handful of materials and retain shared mesh accessors.
    if kind in (0, 3, 8, 9, 12, 13, 16, 17, 18):
        if kind == 12:
            if effect[1] < 0.01:
                return (0.025, 0.028, 0.035)
            return (1.0, 0.69, 0.38) if rgb[0] > 0.8 else (0.65, 0.87, 1.0)
        return tuple(round(float(c) * 4) / 4 for c in np.minimum(1, rgb))
    if kind == 6:
        return (1.0, 0.87, 0.62) if rgb[1] > 0.77 else (0.81, 0.56, 0.37)
    if kind == 10:
        return tuple(max(0.04, min(1.0, float(c) ** 1.4)) for c in rgb)
    if kind == 7:
        return (0.85, 0.77, 0.41) if rgb[0] > 0.98 else (0.55, 0.85, 0.48)
    if kind == 1:
        return (0.34, 0.38, 0.44)
    if kind == 2:
        return (0.42, 0.46, 0.56)
    if kind == 4:
        return (0.56, 0.56, 0.55)
    return (1.0, 1.0, 1.0)


def liquid_shape():
    # Approximate the changing procedural shoreline with a static scalloped
    # edge in the model. The real-time water interface uses per-pixel ripples.
    angle = np.linspace(0, 2 * np.pi, 101, endpoint=False)
    r = (
        0.32
        + 0.039 * np.cos(3 * angle)
        + 0.044 * np.cos(7 * angle)
        + 0.015 * np.sin(21 * angle)
    )
    p = np.vstack(
        (
            [0, 0, 0],
            np.stack([r * np.sin(angle), np.zeros_like(r), r * np.cos(angle)], 1),
        )
    )
    n = np.broadcast_to([0, 1, 0], p.shape)
    indices = np.arange(1, len(p))
    f = np.stack([indices * 0, indices, np.roll(indices, -1)], 1)
    return p, n, p[:, [0, 2]] + 0.5, f


def assemble(path):
    shapes, instances, cameras = layout()
    names = list(shapes)
    package = Package(surfaces())
    grouped = defaultdict(list)
    urban = defaultdict(list)
    cars = []
    geo = {}
    for item in instances:
        x, y, z, yaw = item["pose"].astype(float)
        sx, sy, sz, layer = item["size"].astype(float)
        layer = int(layer)
        effect = item["effect"]
        kind = int(item["tint"][3])
        tint = tint_for(kind, item["tint"][:3], effect)
        # Use full contours for every fallen leaf. Small grass and large
        # branches outside the walkable stretch can share reduced meshes.
        level = 0
        if kind == 10 and not effect[0]:
            level = 1
        if kind == 8 and (abs(z) > 7 or x < -2.1):
            level = 1 if abs(z) < 20 else 2
        if kind in (5, 7) and (abs(z) > 22 or x < -5.0):
            level = 1 if abs(z) < 49 else 2
        name = names[item["ids"][level]]
        if name == "sedan":
            cars.append(np.array([x, y, z]))
        if kind == 20:
            name = "water"
            if layer == 0:
                # Pavers drain faster than the asphalt beside the kerb.
                sx *= 0.494 / 0.664
                sz *= 0.494 / 0.664
        if name in ("plane", "box", "brick", "post"):
            if name == "brick":
                # Periodic running bond. Reuse one mesh for every matching
                # section of the pavement scan; each brick stays selectable.
                offset = tuple(np.round(np.mod(([x + 1.42, z]), 3.08) / 3.08, 4))
                tag = (name, offset, sx)
                if tag not in geo:
                    pos, n, uv, f = shapes[name]
                    uv = pos[:, [0, 2]] * [sx, sz] / 3.08 + offset + 0.002
                    geo[tag] = package.geometry(pos, n, uv, f)
                transform = ([x, y, z], [0.0, 0.0, 0.0, 1.0], [sx, sy, sz])
                grouped[(tag, kind, layer, tint)].append(transform)
            else:
                urban[(name, kind, layer, tint)].append(([x, y, z], [sx, sy, sz], yaw))
            continue
        if name not in geo:
            data = liquid_shape() if name == "water" else shapes[name]
            if name == "tires":
                p, n, uv, f = data
                p = p.copy()
                n = n.copy()
                centre = np.where(p[:, 2] > 0, 1.48, -1.33)
                yz = p[:, 1:] - np.stack([np.full(len(p), 0.353), centre], 1)
                a = -z / 0.354
                m = np.array([[np.cos(a), -np.sin(a)], [np.sin(a), np.cos(a)]])
                p[:, 1:] += (yz @ m) - yz
                n[:, 1:] = n[:, 1:] @ m
                name += str(int(effect[0]))
                data = p, n, uv, f
            geo[name] = package.geometry(*data)
        rot = [0.0, np.sin(yaw * 0.5), 0.0, np.cos(yaw * 0.5)]
        if kind == 6 and np.any(effect[2:]):
            rot = Rotation.from_euler("xzy", [-effect[2], -effect[3], yaw]).as_quat()
        transform = ([x, y, z], rot, [sx, sy, sz])
        grouped[(name, kind, layer, tint)].append(transform)
        if kind == 6 and abs(z) < 3.2 and abs(x) < 2.4 and y < 0.06:
            dew = f"dew{int(effect[1])}"
            if dew not in geo:
                geo[dew] = package.geometry(*shapes[dew])
            grouped[(dew, 19, layer, (1.0, 1.0, 1.0))].append(transform)
    for (tag, kind, layer, tint), poses in grouped.items():
        label = tag if type(tag) is str else tag[0]
        package.mesh(f"{label} · {len(poses)}", geo[tag], kind, layer, tint, poses)
    # Walls, curbs and other solids use world-space projection in WGSL.
    # Bake those UVs on batches of the actual indexed geometry.
    for (name, kind, layer, tint), batch in urban.items():
        p, n, uv, f = shapes[name]
        pos, size, yaw = map(np.array, zip(*batch))
        r = Rotation.from_euler("y", yaw[:, None]).as_matrix()
        verts = (
            np.einsum("nij,ntj->nti", r, p[None] * size[:, None, :]) + pos[:, None, :]
        )
        normals = np.einsum("nij,ntj->nti", r, n[None] / size[:, None, :])
        normals /= np.linalg.norm(normals, axis=2, keepdims=True)
        verts = verts.reshape(-1, 3)
        normals = normals.reshape(-1, 3)
        tri = (f[None] + (np.arange(len(batch)) * len(p))[:, None, None]).reshape(-1, 3)
        if kind in (1, 2, 3):
            st = verts[:, [0, 2]] / {1: 3.08, 2: 3, 3: 2.4}[kind]
            if kind == 1:
                st += [1.42 / 3.08 + 0.002, 0.002]
        elif kind == 12:
            st = np.tile(uv, (len(batch), 1))
        else:
            st = verts[:, [0, 2]] * 0.55
            a = np.abs(normals[:, 1]) < 0.65
            st[a, 0] = (
                np.where(np.abs(normals[a, 0]) > 0.5, verts[a, 2], verts[a, 0]) * 0.53
            )
            st[a, 1] = -verts[a, 1] * 0.53
        shape = package.geometry(verts, normals, st, tri)
        package.mesh(f"{NAMES[kind]} · {len(batch)}", shape, kind, layer, tint)
    package.optics(cameras, cars)
    package.save(path)


if __name__ == "__main__":
    assemble(ROOT / "dist/v2/RainyNight-Avenue.glb")
