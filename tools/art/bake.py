"""Author the small offline RN2 archive. No photos or sounds from V1 are used."""

import io
import struct
import zlib

import cv2 as cv
import leaves
import numpy as np
import transmission
import trees
from mesh import CACHE, OUT, SRC, Model, compact, simplify
from PIL import Image

layers = []
meshes = []


def texture(color, normal, extra=None, size=1024):
    def encode(a, quality):
        if isinstance(a, Image.Image):
            a = np.asarray(a)
        if a.shape[:2] != (size, size):
            a = cv.resize(a, (size, size), interpolation=cv.INTER_AREA)
        stream = io.BytesIO()
        Image.fromarray(a).save(
            stream, format="JPEG", quality=quality, subsampling=0, optimize=True
        )
        return stream.getvalue()

    out = [encode(color, 91), encode(normal, 90)]
    if extra is not None:
        out.append(encode(extra, 91))
    else:
        out.append(b"")
    layers.append(out)


def surface(name, size):
    def im(k):
        return Image.open(SRC / name / (k + ".jpg"))

    color = np.asarray(im("Diffuse").convert("RGB"))
    params = np.asarray(im("arm").convert("RGB"))
    norm = np.asarray(im("nor_gl"))[:, :, :2]
    color = np.uint8(color * (0.78 + 0.22 * params[:, :, 0:1] / 255))
    texture(
        color, np.dstack((norm, params[:, :, 1])), im("Displacement").convert("L"), size
    )


def model_texture(m, sub=0, size=512, cutout=False):
    mat = m.doc["materials"][sub]
    desc = mat["pbrMetallicRoughness"]

    def im(o):
        return np.asarray(m.image(o["index"]).convert("RGB"))

    color = im(desc["baseColorTexture"])
    norms = im(mat["normalTexture"])
    arm = im(desc["metallicRoughnessTexture"])
    if m.folder.suffix != ".glb":
        color = np.uint8(color * (0.71 + 0.29 * arm[:, :, 0:1] / 255))
    extra = Image.open(m.folder / "alpha.jpg").convert("L") if cutout else arm[:, :, 2]
    texture(color, np.dstack((norms[:, :, :2], arm[:, :, 1])), extra, size)


def emit(name, v, tri):
    assert len(v) < 65536 and np.isfinite(v).all() and tri.max() < len(v)
    count = len(v)
    normal = np.int8(np.clip(np.round(v[:, 3:6] * 127.0), -127, 127))
    mesh = (
        struct.pack("<16sII", name.encode(), count, tri.size)
        + np.float32(v[:, :3]).tobytes()
        + normal.tobytes()
        + np.float32(v[:, 6:8]).tobytes()
        + np.uint16(tri).tobytes()
    )
    meshes.append(mesh)
    if not name.startswith("leaf"):
        print(name, len(v), len(tri))


def urban():
    car = Model("car.glb")
    v, f = car.part()
    v[:, :3] *= [2.42, 2.39, 2.43]
    v[:, 1] -= v[:, 1].min()
    # Wheels turn about actual axles. Only tire & hub faces in the wells
    # are split off; the wheel arch and surrounding body remain stationary.
    rad = np.hypot(np.abs(v[:, 2]) - np.where(v[:, 2] > 0, 1.48, 1.33), v[:, 1] - 0.353)
    # Split only complete connected components. A triangle threshold would
    # detach the lip of the fender from the body as the wheel turns.
    from scipy.sparse import coo_matrix
    from scipy.sparse.csgraph import connected_components

    adjacency = coo_matrix(
        (np.ones(f.size), (f.ravel(), np.roll(f, 1, axis=1).ravel())), (len(v),) * 2
    )
    count, idx = connected_components(adjacency, directed=False)
    wheel = (rad < 0.365) & (np.abs(v[:, 0]) > 0.608)
    components = np.ones(count, dtype=bool)
    np.logical_and.at(components, idx, wheel)
    moving = components[idx[f[:, 0]]]
    emit("sedan", *compact(v, f[~moving]))
    emit("tires", *compact(v, f[moving]))
    emit("parked", *simplify(v, f, 6300))
    emit("distant", *simplify(v, f, 1660))
    grate = Model("water_manhole_cover")
    for i in (0, 1):
        v, f = grate.part(i)
        v[:, 1] -= 0.034
        emit("cover" + str(i), *simplify(v, f, 1750))
    lamp = Model("street_lamp_01")
    emit("lamp", *simplify(*lamp.part(), 3950))
    emit("glass", *lamp.part(0, 1))
    emit("bench", *Model("painted_wooden_bench").part())
    grass = Model("grass_medium_01")
    for i, idx in enumerate([0, 6, 2, 7, 3]):
        v, tri = grass.part(idx)
        # Cut down by whole blades so a narrow curved leaf retains its UVs.
        adj = coo_matrix(
            (np.ones(tri.size), (tri.ravel(), np.roll(tri, 1, axis=1).ravel())),
            (len(v),) * 2,
        )
        n, labels = connected_components(adj, directed=False)
        pick = np.random.default_rng(798 + i).choice(n, min(n, 13), replace=False)
        for level, limit in enumerate((13, 4, 1)):
            emit(
                f"tuft{i}_{level}",
                *compact(v, tri[np.isin(labels[tri[:, 0]], pick[:limit])]),
            )
    v, tri = Model("shrub_01").part()
    mask = v[tri, 0].mean(1) > -0.18
    plant, idx = compact(v, tri[mask])
    plant[:, 0] -= 0.5 * (plant[:, 0].min() + plant[:, 0].max())
    for j, count in enumerate((690, 230, 70)):
        emit(f"plant{j}", *simplify(plant, idx, count))


def package():
    OUT.mkdir(exist_ok=True)
    CACHE.mkdir(exist_ok=True, parents=True)
    tree = Model("tree_small_02")
    surface("pavement_04", 1024)
    surface("asphalt_02", 1024)
    surface("sparse_grass", 768)
    surface("concrete_pavement_02", 512)
    model_texture(tree, 2, 1024)
    model_texture(tree, 0, 512)
    texture(*trees.sprays())
    model_texture(Model("shrub_01"), size=512, cutout=True)
    model_texture(Model("grass_medium_01"), size=512, cutout=True)
    model_texture(Model("water_manhole_cover"), size=512)
    model_texture(Model("street_lamp_01"))
    model_texture(Model("painted_wooden_bench"))
    model_texture(Model("car.glb"), size=1024)
    tiles = leaves.atlas(emit)
    transmission.build()
    texture(*tiles[0])
    surface("concrete_wall_004", 512)
    surface("bark_willow", 768)
    for tile in tiles[1:]:
        texture(*tile)
    trees.trees(tree, emit)
    urban()
    with (OUT / "avenue.rn2").open("wb") as out:
        out.write(struct.pack("<4sII", b"RN2\x00", len(layers), len(meshes)))
        for i, layer in enumerate(layers):
            for data in layer:
                out.write(struct.pack("<I", len(data)))
                out.write(data)
            print("material", i, sum(map(len, layer)))
        blob = zlib.compress(b"".join(meshes), 8)
        print("geometry", len(blob))
        out.write(blob)
        print("total", out.tell())


if __name__ == "__main__":
    package()
