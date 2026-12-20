"""Bake reflectance, angular response and soft depth masks from the registered survey.

Only static material maps are exported. No video or frames are read by the demo.
"""
import argparse
from pathlib import Path

import numpy as np
import cv2 as cv
from scipy.ndimage import gaussian_filter1d

from calibrate import ASSETS, WORK, W, H, FPS, frames, stabilized


def smooth(a, b, x):
    t = np.clip((x-a)/(b-a), 0, 1)
    return t*t*(3-2*t)


def polygon(points):
    m = np.zeros((H, W), np.uint8)
    cv.fillPoly(m, [np.int32(points)], 255, cv.LINE_AA)
    return m.astype('f')/255


def geometry():
    """Tree bases and silhouette extrema digitized in the optical reference frame."""
    near = [(1683,0), (1691,22), (1685,45), (1698,72), (1690,102), (1691,118),
            (1683,126), (1685,146), (1675,175), (1669,181), (1661,225), (1667,242),
            (1680,282), (1677,318), (1680,344), (1669,371), (1670,413), (1674,444),
            (1669,487), (1663,539), (1671,567), (1664,639), (1653,676), (1619,710),
            (1678,748), (1837,777), (1903,726), (1860,659), (1873,618), (1859,554),
            (1847,537), (1856,506), (1851,477), (1844,467), (1864,430), (1860,394),
            (1866,374), (1858,354), (1859,332), (1844,293), (1851,247), (1841,220),
            (1841,163), (1832,139), (1838,97), (1832,66), (1834,0)]
    trees = [
        (693, near),
        (349, [(1291,0),(1298,117),(1293,147),(1296,182),(1290,206),(1297,269),
               (1296,311),(1290,343),(1273,360),(1349,364),(1345,331),(1345,276),
               (1339,217),(1335,176),(1338,130),(1333,0)]),
        (269, [(1184,0),(1187,134),(1183,183),(1184,254),(1198,256),(1204,273),
               (1243,273),(1232,251),(1231,167),(1221,81),(1220,0)]),
        (247, [(1159,0),(1161,80),(1158,139),(1158,217),(1148,250),(1185,250),
               (1183,120),(1183,0)]),
        (214, [(1110,0),(1112,61),(1122,154),(1123,210),(1114,218),(1149,218),
               (1144,171),(1134,99),(1135,0)]),
        (200, [(1101,0),(1110,205),(1119,205),(1109,0)]),
        (194, [(1086,0),(1090,198),(1099,198),(1096,0)]),
        (451, [(450,0),(455,58),(467,166),(477,237),(493,306),(502,451),
               (547,454),(541,377),(533,316),(504,166),(493,52),(507,0)]),
        (389, [(253,0),(311,387),(381,384),(344,0)]),
    ]
    rng = np.random.default_rng(67)
    # A fine, band-limited edge on bark. A perfectly straight edge looks cut out
    # when backlit. Trunks farther from the lens have less edge displacement.
    noise = cv.resize(rng.normal(size=(420, 490)).astype('f'), (W, H), interpolation=cv.INTER_CUBIC)
    y, x = np.indices((H, W), dtype='f')
    depth = np.zeros_like(x)
    cover = np.zeros_like(x)
    for base, hull in trees:
        alpha = cv.remap(polygon(hull), x+noise*base*.0014, y, cv.INTER_LINEAR)
        spread = max(base * .046, 7)
        foot = 1-smooth(base-spread, base+spread*.51, y+noise*base*.006)
        if base==451 or base==389:
            alpha *= 1-smooth(0, 48, 45-y)
        alpha = cv.GaussianBlur(alpha*foot, (5,5), .72)
        depth[alpha>0.001] = base/800
        cover = np.maximum(cover,alpha)
    road_y = np.interp(x, [1100, 1236, 1348, 1477, 1660, 1920], [183, 262, 319, 386, 479, 599]).astype('f')
    curb = np.interp(x, [1050, 1240, 1350, 1570, 1920], [151, 181, 197, 228, 281]).astype('f')
    road = smooth(curb-1, curb+6, y) * (1-smooth(road_y-1, road_y+3, y+noise*.55))
    road *= smooth(1086, 1174, x)
    horizon = np.interp(x, [0, 470, 760, 905, 1030, 1100, 1210, 1290, 1510, 1920],
                        [337, 272, 221, 201, 191, 192, 208, 230, 279, 350]).astype('f')
    ground = smooth(horizon-27, horizon+6, y+noise*1.7)
    ground = np.maximum(road, ground)
    return x, y, depth, road, ground, cover


def dehaze(bgr):
    # Local airlight is estimated from the lower envelope of each channel.
    # Multiple opening sizes retain the microstructure on wet bricks and grass.
    small = cv.resize(bgr, (W//3, H//3), interpolation=cv.INTER_AREA)
    black = cv.erode(small, np.ones((5, 6), np.uint8))
    floor = cv.GaussianBlur(cv.dilate(black, np.ones((4, 4), np.uint8)), (9, 9), 2)
    floor = cv.resize(floor, (W, H), interpolation=cv.INTER_LINEAR)
    residual = cv.subtract(bgr, floor)
    clean = np.maximum(residual.astype('f') - 3.5, 0)
    return np.clip(clean * (1.05 + .0032 * np.minimum(115, floor)), 0, 255).astype('B')


def get_surveys(path, track):
    # Temporal median rejects intermittent rain, droplets, and most sensor grain.
    key = [7, 19, 32, 42, 57, 66, 74, 82, 93, 103, 112, 120, 129, 138, 147,
           157, 166, 176, 184, 191, 199, 208, 220, 238, 325, 371, 424, 510]
    frames_wanted = {i+delta for i in key for delta in [-1, 0, 1]}
    for n, f in frames(path):
        if n > max(key)+1:
            break
        if n not in frames_wanted:
            continue
        cur = stabilized(f, track[n])
        if n-1 in key:
            median = cv.max(cv.min(a, b), cv.min(cv.max(a, b), cur))
            yield n-1, median
        if n+1 in key:
            a = cur
        if n in key:
            b = cur


def camera_curve(track):
    # Compress 600 subpixel matches into a continuous low-pass camera path.
    # Dampen the initial tilt and close the loop before sampling the spline.
    center = track@np.array([960, 540, 1])-np.array([960, 540])
    roll = (track[:, 1, 0]-track[:, 0, 1])*.5
    signal = np.column_stack((center, roll))
    t = np.arange(len(signal))/FPS
    signal = gaussian_filter1d(signal, 3.8, axis=0)
    signal[:, :2] = np.tanh(signal[:, :2]/[32, 58]) * [17, 22]
    signal[:, 2] = np.tanh(signal[:, 2]*80)*.005
    # Put most of the return pan in the last two seconds of darkness.
    signal += smooth(16.4, 19.96, t[:, None])*(signal[0]-signal[-1])
    signal = gaussian_filter1d(signal, 2.5, axis=0, mode='wrap')
    samples = np.column_stack([np.interp(np.arange(160)/8, t, col) for col in signal.T])
    samples.astype('<f4').tofile(ASSETS/'camera.f32')


def bake(path):
    track = np.load(WORK/'registration.npy')
    camera_curve(track)
    x, y, depth, road, ground, cover = geometry()
    # Geometry is kept lossless. Green encodes trunk depth via projected base y.
    cv.imwrite(str(ASSETS/'geometry.png'),
               np.uint8(np.rint(255*np.dstack((road, depth, ground, cover)))),
               [cv.IMWRITE_PNG_COMPRESSION, 7])
    material = np.zeros((H, W, 3), np.uint8)
    peaks = np.zeros((H, W, 4), np.uint8)
    strength = np.zeros((H, W), np.uint8)
    dark = []
    # Exclude both moving cars and their lamp reflections from the material.
    verge = np.interp(x, [975, 1040, 1120, 1170, 1240, 1350, 1420, 1620, 1920],
                      [200, 192, 217, 253, 278, 335, 370, 471, 616]).astype('f')
    visible = smooth(verge-6, verge+6, y)
    visible = np.maximum(visible, 1-smooth(935, 1060, x))
    visible[(x>1610) & (y>434) & (y<640) & (depth>0)] = 0
    for n, f in get_surveys(path, track):
        if n > 300:
            dark.append(f)
            continue
        if n == 238:
            after = f
            continue
        if n == 220:
            # A glancing angle exposes some wet bricks otherwise hidden in the
            # shadow of the nearest tree. Preserve a separate angular lobe.
            grazing = cv.cvtColor(f, cv.COLOR_BGR2GRAY).astype('f')
            brick = np.clip(grazing-7., 0., 255.) * smooth(535, 755, y) * smooth(1320, 1610, x)
            brick *= 1-cover
            # Remove the broad veil of mist from the bark's relief signal.
            relief = grazing - cv.GaussianBlur(grazing, (49, 49), 11)
            bark = np.clip(116+6.*relief+(grazing-27.)*1.65, 0, 255)
            bark = bark * smooth(1550, 1690, x) * cover
            continue
        if n == 42:
            # Facades, hedge and parked vehicle catch light independently.
            backdrop = dehaze(f)
            # The outer lane is unobstructed at this angle. Split the diffuse
            # return of the kerb from the shallow relief of the blacktop. Only
            # high frequencies are kept so the specular lobes can move freely.
            lane = cv.cvtColor(f, cv.COLOR_BGR2GRAY).astype('f')
            flat = cv.GaussianBlur(lane, (23, 15), 4)
            bumps = np.clip((lane-flat)/(flat*.11 + 5.), -1., 1.)
            bumps *= smooth(1245, 1440, x) * smooth(206, 275, y) * (1-cover)
            rim = np.interp(x, [1236,1348,1477,1660,1920], [262,319,386,479,599]).astype('f')
            kerb = smooth(-25, 3, y-rim) * (1-smooth(14, 29, y-rim)) * smooth(1255, 1362, x) * (1-cover)
            edging = backdrop * kerb[:, :, None]
            matte = (1-smooth(44, 98, y)) + smooth(1330, 1390, x)
            matte = np.maximum(1-smooth(928, 1085, x), np.minimum(matte, 1))
            matte *= 1-smooth(173+(x-1160)*.15, 185+(x-1160)*.15, y)
            matte = np.maximum(matte, 1-smooth(900, 1040, x))
            backdrop = np.uint8(backdrop*matte[:, :, None])
        if n > 211:
            continue
        bgr = dehaze(f)
        # Glints from the lamp itself are optical ghosts, rendered separately.
        b, g, r = cv.split(bgr)
        ghost = (b>48) & (g>45) & (r<g*.78) & (x<910) & (y>600) & (b>g*.74)
        ghost = cv.dilate(ghost.astype('B'), np.ones((9,9),np.uint8)).astype(bool)
        bgr[ghost] = 0
        peak = np.max(bgr, axis=2)
        bright = peak > strength
        material[bright] = bgr[bright]
        strength[bright] = peak[bright]
        # These are aperture bands, not timestamps. The two cars contribute
        # to the same four lobes, selected at runtime by incident angle.
        band = 0 if n <= 66 else 1 if n <= 103 else 2 if n <= 129 else 3
        if n >= 157:
            band = 2 if n < 184 else 3
        peaks[:, :, band] = np.maximum(peaks[:, :, band], peak)
    night = np.uint8(np.median(dark, axis=0))
    # Correct the distant facade's ~11 px parallax relative to the ground.
    distant = 1-smooth(183, 335, y)
    night = cv.remap(night, x-10*distant*smooth(1050,1450,x), y+3*distant, cv.INTER_CUBIC,
                     borderMode=cv.BORDER_REPLICATE)
    amber = cv.subtract(after, night)
    # Keep only the location of light returning from the tail lamps.
    red = cv.subtract(amber[:, :, 2], amber[:, :, 0])
    red = cv.GaussianBlur(red, (5, 5), .8)
    red = np.uint8(np.minimum(255, red.astype('f')*3.7) * smooth(650, 1260, x))
    late = np.uint8(np.dstack((bark, brick, red)))
    cv.imwrite(str(ASSETS/'tail.png'), cv.resize(late, (W//2,H//2), interpolation=cv.INTER_AREA))
    # Keep silhouettes unlit except for the very fine rim on the left sapling.
    raised = cover * smooth(990, 1080, x)
    visible *= (1-raised) * (1-road)
    backdrop = backdrop*(1-road[:, :, None])*(1-raised[:, :, None])
    # A small amount of soft light is baked into the reflectance of the hedge.
    color = np.maximum(material*visible[:, :, None], backdrop*(1-visible[:,:,None]))
    color = np.maximum(color, edging)
    values = np.clip((peaks.astype('f')+5.) / (strength[:, :, None].astype('f')+5.), 0., 1.)
    values = cv.GaussianBlur(values, (3, 3), .66)
    # Weak pixels cannot give a reliable BRDF. Regularize them toward matte.
    values = 1-(1-values)*smooth(8, 65, strength.astype('f'))[:, :, None]
    values = 1-(1-values)*visible[:, :, None]
    # The road and leaf coverage are disjoint. Reuse the red channel under
    # the asphalt mask to store signed surface relief at no extra fetch cost.
    values[:, :, 0] = values[:, :, 0]*(1-road) + (.5+.5*bumps)*road
    cv.imwrite(str(ASSETS/'response.png'),
               cv.resize(np.uint8(np.rint(values[:, :, [2,1,0,3]]*255)), (1280,720),
                         interpolation=cv.INTER_AREA),
               [cv.IMWRITE_PNG_COMPRESSION, 6])
    # The inverse registration resamples the surface once and GPU filtering a
    # second time. Restore high-frequency contrast only on foreground edges.
    color = color.astype('f')
    blur = cv.GaussianBlur(color, (7, 7), 1.1)
    detail = np.clip(color - blur, -55, 68)
    amount = smooth(265, 512, y) * (1-road) * (1-cover)
    color += detail * (amount[:, :, None] * 0.41)
    cv.imwrite(str(ASSETS/'surface.jpg'), np.uint8(np.clip(color, 0, 255)),
               [cv.IMWRITE_JPEG_QUALITY, 96, cv.IMWRITE_JPEG_SAMPLING_FACTOR,
                cv.IMWRITE_JPEG_SAMPLING_FACTOR_444])
    # Lifting the encoded values prevents compression bands in the shadows.
    cv.imwrite(str(ASSETS/'night.jpg'), np.uint8(np.sqrt(night.astype('f')/255)*255),
               [cv.IMWRITE_JPEG_QUALITY, 95, cv.IMWRITE_JPEG_SAMPLING_FACTOR,
                cv.IMWRITE_JPEG_SAMPLING_FACTOR_444])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path)
    bake(parser.parse_args().source)
