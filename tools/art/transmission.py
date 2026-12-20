"""Author a separate backlit colour atlas in the exact UVs of the scanned blades.

LeafSet027 has a scattering photograph. For sets without it, preserve the
scanned pigment, estimate ribs from local relief and suppress dark lesions.
The resulting RGB is a proxy for transmitted light, not a measured BTDF.
"""

from zipfile import ZipFile

import cv2 as cv
import numpy as np
from leaves import SPECIES, TILE, scan
from mesh import OUT, SRC
from PIL import Image
from scipy.ndimage import distance_transform_edt


def channel(set_id, key):
    with ZipFile(SRC / f"LeafSet{set_id:03d}.zip") as z:
        item = next(name for name in z.namelist() if name.endswith("_" + key + ".jpg"))
        img = cv.imdecode(np.frombuffer(z.read(item), "u1"), 1)
        return cv.cvtColor(img, cv.COLOR_BGR2RGB)


def transmission(set_id, index):
    color, _, _, labels, stats, ids = scan(set_id)
    label = ids[index]
    x, y, w, h, _ = stats[label]
    bounds = np.s_[y : y + h, x : x + w]
    keep = labels[bounds] == label
    nearest = distance_transform_edt(~keep, return_distances=False, return_indices=True)

    if set_id == 27:
        back = channel(set_id, "Scattering")[bounds].copy()
    else:
        rgb = color[bounds][tuple(nearest)].astype("f") / 255.0
        height = channel(set_id, "Displacement")[bounds][:, :, 0][
            tuple(nearest)
        ].astype("f")
        # Local positive relief and fine light markings identify many veins.
        # Never treat whole-blade position above the scanner as thickness.
        contrast = height - cv.GaussianBlur(height, (0, 0), 4.0)
        luminance = rgb @ np.float32([0.27, 0.64, 0.09])
        bright = luminance - cv.GaussianBlur(luminance, (0, 0), 4.0)
        veins = np.clip(
            (contrast - 2.0) * 0.047 + np.maximum(bright - 0.035, 0.0) * 3.4, 0.0, 0.86
        )
        veins = cv.GaussianBlur(veins, (0, 0), 0.60)
        width = distance_transform_edt(np.pad(keep, 1))[1:-1, 1:-1]
        rim = 1.0 - np.clip(width / (0.033 * min(w, h)), 0.0, 1.0)
        # Narrow stems and lesions stay dark as the thin edges brighten.
        stem = np.clip((np.arange(h) / h - 0.76) / 0.18, 0.0, 1.0)[:, None] * np.clip(
            1.0 - width / 12.0, 0.0, 1.0
        )
        vitality = np.clip((luminance - 0.095) / 0.44, 0.07, 1.0)
        amount = (
            (0.91 + 0.20 * rim)
            * (1.0 - 0.74 * veins)
            * (1.0 - 0.72 * stem)
            * (0.32 + 0.68 * vitality)
        )
        red, green, blue = rgb.transpose(2, 0, 1)
        back = np.stack(
            [red * 0.95 + green * 0.35, green * 1.14 + red * 0.065, blue * 0.28], 2
        )
        back = np.uint8(np.clip(back * amount[:, :, None] * 255.0, 0.0, 255.0))
    back = back[tuple(nearest)]
    if set_id == 7:
        back = np.rot90(back).copy()
    back = cv.resize(back, (TILE - 16, TILE - 16), interpolation=cv.INTER_AREA)
    return np.pad(back, ((8, 8), (8, 8), (0, 0)), mode="edge")


def build():
    # Same four 2x2 quadrants as albedo array layers 13, 16, 17 and 18.
    atlas = np.zeros((TILE * 4, TILE * 4, 3), "u1")
    for i, blade in enumerate(SPECIES):
        x = (i % 2 + 2 * ((i // 4) % 2)) * TILE
        y = (i // 2 % 2 + 2 * (i // 8)) * TILE
        atlas[y : y + TILE, x : x + TILE] = transmission(*blade)
    OUT.mkdir(parents=True, exist_ok=True)
    Image.fromarray(atlas).save(
        OUT / "transmission.jpg", quality=92, subsampling=0, optimize=True
    )


if __name__ == "__main__":
    build()
