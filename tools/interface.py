"""Build the fixed UI labels and transport pictograms at 3× logical resolution."""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ASSETS = Path("assets")
ASSETS.mkdir(exist_ok=True)
FONT = Path("C:/Windows/Fonts")
S = 3
CW = 192
CH = 64
sheet = Image.new("L", (CW * 8 * S, CH * 12 * S))
draw = ImageDraw.Draw(sheet)
numbers = ImageFont.truetype(str(FONT / "consola.ttf"), 26 * S)
body = ImageFont.truetype(str(FONT / "msyh.ttc"), 27 * S)
title = ImageFont.truetype(str(FONT / "msyhbd.ttc"), 29 * S)


def center(n):
    return ((n % 8 + 0.5) * CW * S, (n // 8 + 0.5) * CH * S)


def text(n, s, font):
    x, y = center(n)
    bounds = draw.textbbox((0, 0), s, font)
    draw.text(
        (x - (bounds[0] + bounds[2]) / 2, y - (bounds[1] + bounds[3]) / 2), s, 255, font
    )


for i, letter in enumerate("0123456789:%×"):
    text(i, letter, numbers)
labels = [
    "画面与声音",
    "音量",
    "雨量",
    "雾气",
    "车灯",
    "曝光",
    "手持镜头",
    "重置",
    "暂停",
    "播放",
    "静音",
    "开启声音",
    "调节",
    "全屏",
    "退出全屏",
    "无音频设备",
    "关闭",
    "重新播放",
]
for i, s in enumerate(labels):
    text(i + 24, s, title if i == 0 else body)


def icon(n):
    x, y = center(n)

    def xy(px, py):
        return x + (px - 12) * 2 * S, y + (py - 12) * 2 * S

    def line(points, width=1.85):
        coords = [xy(*pt) for pt in points]
        draw.line(coords, 255, round(width * 2 * S), joint="curve")
        for cx, cy in [coords[0], coords[-1]]:
            r = width * S
            draw.ellipse((cx - r, cy - r, cx + r, cy + r), 255)

    if n == 14:
        draw.polygon([xy(5.8, 3), xy(20.5, 12), xy(5.8, 21)], 255)
    if n == 15:
        for x0 in (5.8, 14):
            draw.rounded_rectangle([xy(x0, 3.9), xy(x0 + 4.2, 20.1)], S * 1.4, 255)
    if n in (16, 17):
        line([(3, 9), (6.5, 9), (11.2, 5), (11.2, 19), (6.5, 15), (3, 15), (3, 9)])
        if n == 16:
            for r in (5, 9):
                draw.arc(
                    [xy(12 - r, 12 - r), xy(12 + r, 12 + r)],
                    -44,
                    44,
                    255,
                    width=round(3.75 * S),
                )
        else:
            line([(15, 9.3), (20.4, 14.7)])
            line([(15, 14.7), (20.4, 9.3)])
    if n == 18:
        for cy, cx in [(5.5, 8), (12, 16), (18.5, 10.5)]:
            line([(3, cy), (cx - 2.2, cy)])
            line([(cx + 2.2, cy), (21, cy)])
            draw.ellipse(
                [xy(cx - 2.55, cy - 2.55), xy(cx + 2.55, cy + 2.55)],
                0,
                255,
                round(3.3 * S),
            )
    if n in (19, 20):
        for a in (-1, 1):
            for b in (-1, 1):
                i, j = (8.1, 3.4) if n == 19 else (3.4, 8.1)
                line(
                    [
                        (12 + j * a, 12 + i * b),
                        (12 + i * a, 12 + i * b),
                        (12 + i * a, 12 + j * b),
                    ]
                )
    if n == 21:
        line([(5, 5), (19, 19)])
        line([(5, 19), (19, 5)])
    if n == 22:
        draw.arc([xy(3.7, 3.7), xy(20.3, 20.3)], -148, 180, 255, width=round(3.6 * S))
        line([(2.8, 3.4), (2.8, 8.2), (7.5, 8.2)])
    if n == 23:
        line([(3.3, 7.1), (7.7, 2.7)])
        line([(4.0, 15.2), (15.6, 3.6)])
        line([(7.0, 21.1), (20.0, 8.1)])
        line([(16.0, 20.7), (20.7, 16.0)])


for i in range(14, 24):
    icon(i)
# Shared view picker and keyboard reference for both targets.
for i, label in enumerate(
    [
        "林荫道",
        "落叶",
        "水洼",
        "对街",
        "回望",
        "俯瞰",
        "自由",
        "夜晚",
        "白天",
        "湿润",
        "干燥",
        "实景",
        "法线",
        "粗糙度",
        "深度",
        "阴影",
        "线框",
        "漫游",
        "停驻",
        "操作",
        "叶片透光",
        "移动",
        "升降",
        "慢移",
        "横滚",
        "环视",
        "焦距",
        "切换机位",
        "昼夜",
        "干湿",
        "查看材质",
        "自动漫游",
        "调节",
        "重置",
        "隐藏界面",
        "T",
        "W A S D",
        "Q  E",
        "Shift  /  C",
        "Z  X",
        "拖动",
        "滚轮",
        "1  —  6",
        "B",
        "U",
        "V",
        "G",
        "P",
        "0",
        "H",
        "快慢",
        "景深",
        "O",
        "帮助",
    ]
):
    text(42 + i, label, body)
sheet = sheet.resize((8 * CW, 12 * CH), Image.Resampling.LANCZOS)
sheet.save(ASSETS / "interface.png", optimize=True)

# Headlamps shining through a pair of rain streaks.
app = Image.new("RGBA", (1024, 1024))
pen = ImageDraw.Draw(app)
pen.rounded_rectangle((26, 26, 998, 998), 228, (13, 20, 30, 255))
for x, y, dx, dy, c in [
    (335, 201, -87, 262, (141, 159, 186, 255)),
    (530, 126, -116, 376, (210, 222, 240, 255)),
    (732, 235, -79, 239, (141, 159, 186, 255)),
]:
    pen.line((x, y, x + dx, y + dy), c, 33)
for x in (337, 688):
    for i in range(210, 64, -1):
        t = (1 - (i - 64) / 146) ** 3
        c = tuple(
            round(lo * (1 - t) + hi * t) for lo, hi in zip((13, 20, 30), (250, 190, 98))
        )
        pen.ellipse((x - i, 678 - i * 0.7, x + i, 678 + i * 0.7), c)
    pen.ellipse((x - 67, 632, x + 67, 724), (255, 242, 204))
app = app.resize((256, 256), Image.Resampling.LANCZOS)
app.save(ASSETS / "rain.png")
app.save(ASSETS / "rain.ico", sizes=[(v, v) for v in (16, 24, 32, 48, 64, 128, 256)])
