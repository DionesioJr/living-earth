# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy", "pillow"]
# ///
from pathlib import Path

import numpy as np
from PIL import Image

ASSETS = Path(__file__).resolve().parents[2] / "assets" / "vegetation"
CELL = 1024
STRIP = 128
PALM_CELL = 5
GREEN_DARK, GREEN, GREEN_LIGHT, GREEN_YOUNG = (32, 53, 22), (45, 70, 27), (59, 85, 32), (82, 105, 39)
DRY, HUSK, RIB, FIBRE = (96, 80, 56), (112, 122, 40), (128, 126, 58), (104, 78, 50)
STRIPS = (GREEN, GREEN_DARK, GREEN_LIGHT, GREEN_YOUNG, DRY, HUSK, RIB, FIBRE)
MARGIN = 16


def noise(random: np.random.Generator, size: tuple[int, int], cell: tuple[int, int]) -> np.ndarray:
    small = random.random((size[0] // cell[0] + 2, size[1] // cell[1] + 2))
    image = Image.fromarray((small * 255).astype(np.uint8))
    grown = image.resize((size[1] + 2 * cell[1], size[0] + 2 * cell[0]), Image.Resampling.BICUBIC)
    return np.asarray(grown, dtype=float)[: size[0], : size[1]] / 255.0 - 0.5


def strip(random: np.random.Generator, color: tuple, is_leaf: bool) -> np.ndarray:
    size = (STRIP, CELL)
    across = np.linspace(-1.0, 1.0, STRIP)[:, None] * np.ones(size)
    along = np.linspace(0.0, 1.0, CELL)[None, :] * np.ones(size)
    tone = 1.0 + noise(random, size, (24, 96)) * 0.35 + noise(random, size, (3, 3)) * 0.14
    tone += noise(random, size, (2, 128)) * (0.28 if is_leaf else 0.12)
    pixels = np.array(color, dtype=float)[None, None, :] * tone[:, :, None]
    if is_leaf:
        rib = np.exp(-((across / 0.055) ** 2))[:, :, None]
        pixels = pixels * (1.0 - rib * 0.6) + np.array(RIB, dtype=float) * rib * 0.6
        tip = np.clip((along - 0.86) / 0.14 + noise(random, size, (10, 30)) * 1.6 - 0.2, 0.0, 1.0)[:, :, None]
        pixels = pixels * (1.0 - tip * 0.75) + np.array(DRY, dtype=float) * tip * 0.75
    return np.clip(pixels, 0, 255)


def replace_cell(name: str, cell: np.ndarray) -> None:
    path = ASSETS / name
    atlas = np.array(Image.open(path).convert("RGBA"))
    atlas[PALM_CELL * CELL : (PALM_CELL + 1) * CELL] = cell
    Image.fromarray(atlas).save(path, optimize=True)


def main() -> None:
    random = np.random.default_rng(1953)
    color = np.zeros((CELL, CELL, 4), dtype=np.uint8)
    normal = np.zeros((CELL, CELL, 4), dtype=np.uint8)
    normal[:, :] = (128, 128, 255, 255)
    for index, tint in enumerate(STRIPS):
        rows = slice(index * STRIP, (index + 1) * STRIP)
        color[rows, :, :3] = strip(random, tint, index <= 4)
        color[index * STRIP + MARGIN : (index + 1) * STRIP - MARGIN, :, 3] = 255
        if index <= 4:
            slope = np.linspace(-1.0, 1.0, STRIP)
            lean = (128 + np.where(np.abs(slope) > 0.05, np.sign(slope) * -34, 0)).astype(np.uint8)
            normal[rows, :, 1] = lean[:, None]
    replace_cell("leaves_color.png", color)
    replace_cell("leaves_normal.png", normal)


if __name__ == "__main__":
    main()
