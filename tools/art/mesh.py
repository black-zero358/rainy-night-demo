"""Minimal reader for the pinned, uncompressed glTF assets. No code from
downloaded packages is run. All dimensions are converted to metres."""

import io
import json
import struct
import subprocess
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / ".work/sources"
OUT = ROOT / "assets"
CACHE = ROOT / ".work/v2"


class Model:
    def __init__(self, name):
        folder = SRC / name
        if name.endswith(".glb"):
            data = folder.read_bytes()
            assert data[:4] == b"glTF"
            end = 20 + int.from_bytes(data[12:16], "little")
            self.doc = json.loads(data[20:end])
            self.binary = memoryview(data)[end + 8 :]
        else:
            self.doc = json.loads((folder / (name + ".gltf")).read_text())
            self.binary = memoryview(
                (folder / self.doc["buffers"][0]["uri"]).read_bytes()
            )
        self.folder = folder

    def array(self, index):
        a = self.doc["accessors"][index]
        view = self.doc["bufferViews"][a["bufferView"]]
        dtype = np.dtype({5123: "<u2", 5125: "<u4", 5126: "<f4"}[a["componentType"]])
        width = {"VEC3": 3, "VEC2": 2, "SCALAR": 1}[a["type"]]
        return np.ndarray(
            (a["count"], width),
            dtype,
            self.binary,
            view.get("byteOffset", 0) + a.get("byteOffset", 0),
            (view.get("byteStride", dtype.itemsize * width), dtype.itemsize),
        )

    def image(self, index):
        im = self.doc["images"][self.doc["textures"][index]["source"]]
        if "uri" in im:
            return Image.open(self.folder / im["uri"])
        view = self.doc["bufferViews"][im["bufferView"]]
        i = view.get("byteOffset", 0)
        return Image.open(io.BytesIO(self.binary[i : i + view["byteLength"]]))

    def part(self, mesh=0, sub=0):
        p = self.doc["meshes"][mesh]["primitives"][sub]
        att, idx = p["attributes"], self.array(p["indices"]).reshape(-1, 3)
        tex = self.doc["materials"][p["material"]]["pbrMetallicRoughness"][
            "baseColorTexture"
        ]
        uv = self.array(att["TEXCOORD_" + str(tex.get("texCoord", 0))]).copy()
        transform = tex.get("extensions", {}).get("KHR_texture_transform", {})
        uv *= transform.get("scale", [1.0, 1.0])
        uv += transform.get("offset", [0.0, 0.0])
        return np.hstack(
            [self.array(att["POSITION"]), self.array(att["NORMAL"]), uv]
        ), idx


def compact(v, tri):
    ids, idx = np.unique(tri.ravel(), return_inverse=True)
    return v[ids], idx.reshape(-1, 3)


def simplify(v, tri, target):
    if len(tri) <= target:
        return compact(v, tri)
    data = (
        struct.pack("<III", len(v), len(tri), target)
        + np.ascontiguousarray(v, "<f4").tobytes()
        + np.ascontiguousarray(tri, "<u4").tobytes()
    )
    raw = subprocess.run(
        ["node", str(Path(__file__).with_name("simplify.mjs"))],
        input=data,
        stdout=subprocess.PIPE,
        check=True,
    )
    return compact(v, np.frombuffer(raw.stdout, "<u4").reshape(-1, 3))
