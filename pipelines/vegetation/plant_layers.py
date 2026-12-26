import numpy as np
from PIL import Image, ImageDraw, ImageEnhance

SIZE = 1024
SPRIG, SWARD_MAT, LITTER_MAT = "sprig", "sward_mat", "litter_mat"
GENERATED = (SPRIG, SWARD_MAT, LITTER_MAT)
GREEN_LEAF = ("periwinkle_plant", (0.35, 0.795, 0.61, 0.97))
YELLOW_LEAF = ("periwinkle_plant", (0.145, 0.43, 0.29, 0.725))


def leaf_of(textures: dict, source: tuple) -> Image.Image:
    name, (left, top, right, bottom) = source
    return textures[name].crop((int(left * SIZE), int(top * SIZE), int(right * SIZE), int(bottom * SIZE)))


def stamped(canvas: Image.Image, leaf: Image.Image, center: tuple, length: float, turn: float,
            shade: float, wraps: bool) -> None:
    scale = length / leaf.width
    small = leaf.resize((max(1, int(leaf.width * scale)), max(1, int(leaf.height * scale))), Image.LANCZOS)
    small = small.rotate(turn, Image.BICUBIC, expand=True)
    alpha = small.getchannel("A")
    small = ImageEnhance.Brightness(small.convert("RGB")).enhance(shade).convert("RGBA")
    small.putalpha(alpha)
    x, y = int(center[0] - small.width / 2), int(center[1] - small.height / 2)
    offsets = (-SIZE, 0, SIZE) if wraps else (0,)
    for across in offsets:
        for down in offsets:
            canvas.paste(small, (x + across, y + down), small)


def sprig(textures: dict) -> Image.Image:
    rng = np.random.default_rng(31)
    canvas = Image.new("RGBA", (SIZE, SIZE), (96, 112, 62, 0))
    draw = ImageDraw.Draw(canvas)
    for _ in range(11):
        angle = rng.uniform(-2.8, -0.35)
        reach = rng.uniform(260, 430)
        end = (512 + np.cos(angle) * reach, 640 + np.sin(angle) * reach)
        draw.line([(512, 900), (512 + np.cos(angle) * reach * 0.4, 700 + np.sin(angle) * reach * 0.3), end],
                  fill=(84, 66, 42, 255), width=7)
    leaf = leaf_of(textures, GREEN_LEAF)
    for index in range(150):
        out = np.sqrt(rng.uniform())
        angle = rng.uniform(0, 2 * np.pi)
        center = (512 + np.cos(angle) * out * 430, 500 + np.sin(angle) * out * 420)
        heading = np.degrees(np.arctan2(640 - center[1], center[0] - 512)) + rng.uniform(-55, 55)
        stamped(canvas, leaf, center, rng.uniform(120, 185), heading, 0.55 + 0.65 * index / 150, False)
    return canvas


def blades(draw: ImageDraw.ImageDraw, rng, count: int, colors: tuple, length: tuple, width: tuple,
           shade: tuple) -> None:
    for index in range(count):
        root = rng.uniform(0, SIZE, 2)
        angle = rng.uniform(0, 2 * np.pi)
        long = rng.uniform(*length)
        along = np.array([np.cos(angle), np.sin(angle)]) * long
        across = np.array([-np.sin(angle), np.cos(angle)]) * rng.uniform(*width)
        bow = across * rng.uniform(-2.5, 2.5)
        light = shade[0] + (shade[1] - shade[0]) * index / count
        color = colors[rng.integers(len(colors))]
        fill = tuple(int(min(255, channel * light)) for channel in color) + (int(70 + 185 * index / count),)
        for dx in (-SIZE, 0, SIZE):
            for dy in (-SIZE, 0, SIZE):
                start = root + [dx, dy]
                middle = start + along / 2 + bow
                draw.polygon([tuple(start - across), tuple(middle - across * 0.7), tuple(start + along),
                              tuple(middle + across * 0.7), tuple(start + across)], fill=fill)


def sward_mat(textures: dict) -> Image.Image:
    rng = np.random.default_rng(47)
    canvas = Image.new("RGBA", (SIZE, SIZE), (58, 66, 32, 40))
    draw = ImageDraw.Draw(canvas)
    greens = ((92, 116, 48), (112, 132, 58), (76, 100, 40), (138, 140, 72), (170, 152, 90))
    blades(draw, rng, 2600, greens, (50, 120), (3, 6), (0.45, 0.85))
    leaf = leaf_of(textures, GREEN_LEAF)
    for _ in range(260):
        stamped(canvas, leaf, rng.uniform(0, SIZE, 2), rng.uniform(30, 58), rng.uniform(0, 360),
                rng.uniform(0.7, 1.15), True)
    blades(ImageDraw.Draw(canvas), rng, 2200, greens, (40, 100), (2, 5), (0.8, 1.2))
    return canvas


def litter_mat(textures: dict) -> Image.Image:
    rng = np.random.default_rng(53)
    canvas = Image.new("RGBA", (SIZE, SIZE), (80, 62, 40, 40))
    draw = ImageDraw.Draw(canvas)
    straws = ((158, 134, 86), (128, 104, 66), (182, 160, 108), (98, 78, 50))
    blades(draw, rng, 1500, straws, (50, 140), (2, 5), (0.5, 0.95))
    yellow = leaf_of(textures, YELLOW_LEAF)
    green = leaf_of(textures, GREEN_LEAF)
    for index in range(520):
        leaf = yellow if rng.uniform() < 0.85 else green
        center = rng.uniform(0, SIZE, 2)
        alpha = leaf.getchannel("A")
        brown = ImageEnhance.Color(leaf.convert("RGB")).enhance(rng.uniform(0.3, 0.6)).convert("RGBA")
        brown.putalpha(alpha)
        stamped(canvas, brown, center, rng.uniform(55, 110), rng.uniform(0, 360),
                rng.uniform(0.55, 0.95) * (0.7 + 0.3 * index / 520), True)
    blades(ImageDraw.Draw(canvas), rng, 700, straws, (40, 120), (2, 4), (0.8, 1.15))
    return canvas


PAINTERS = {SPRIG: sprig, SWARD_MAT: sward_mat, LITTER_MAT: litter_mat}
