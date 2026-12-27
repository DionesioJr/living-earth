import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "building_colors"))
sys.path.append(str(Path(__file__).resolve().parents[1]))
os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")

from affine import Affine

from city_registry import bounds_of, detail_bounds_of, detailed_cities

TILE_PIXELS = 512
CLASS_PIXELS = 256
FINE_LEVEL = 14
FAR_LEVEL = 12
MARGIN_PIXELS = 48
BLOCK_PIXELS = 1024
REGIONS = {
    "recife": {
        "fine": (-35.06, -8.22, -34.84, -7.93),
        "far": (-35.15, -8.40, -34.78, -7.85),
    }
}
REGIONS |= {name: {"fine": detail_bounds_of(name), "far": bounds_of(name)} for name in detailed_cities()}


def degrees_of(level: int) -> float:
    return 180 / 2**level


def tile_range(bounds: tuple[float, ...], snapped: int, level: int) -> tuple[int, int, int, int]:
    west, south, east, north = bounds
    size = degrees_of(snapped)
    scale = 2 ** (level - snapped)
    first_x, last_x = int((west + 180) // size), int((east + 180) // size) + 1
    first_y, last_y = int((90 - north) // size), int((90 - south) // size) + 1
    return first_x * scale, first_y * scale, last_x * scale, last_y * scale


class Area:
    def __init__(self, region: str, name: str):
        self.name = name
        self.level = FINE_LEVEL if name == "fine" else FAR_LEVEL
        self.tiles = tile_range(REGIONS[region][name], FAR_LEVEL, self.level)
        first_x, first_y, last_x, last_y = self.tiles
        self.width = (last_x - first_x) * TILE_PIXELS
        self.height = (last_y - first_y) * TILE_PIXELS
        self.pixel = degrees_of(self.level) / TILE_PIXELS
        self.west = first_x * degrees_of(self.level) - 180
        self.north = 90 - first_y * degrees_of(self.level)
        self.transform = Affine(self.pixel, 0, self.west, 0, -self.pixel, self.north)

    def bounds(self) -> tuple[float, float, float, float]:
        return self.west, self.north - self.height * self.pixel, self.west + self.width * self.pixel, self.north

    def blocks(self):
        for top in range(0, self.height, BLOCK_PIXELS):
            for left in range(0, self.width, BLOCK_PIXELS):
                rows = slice(top, min(top + BLOCK_PIXELS, self.height))
                columns = slice(left, min(left + BLOCK_PIXELS, self.width))
                yield rows, columns
