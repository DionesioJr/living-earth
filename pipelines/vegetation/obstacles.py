import json
import math
import zlib
from pathlib import Path

import numpy as np
import shapely
from rasterio.features import rasterize
from rasterio.transform import from_bounds
from shapely import LineString, Polygon

from regions import LEVEL, REGIONS_DIR, tile_bounds

METRES_PER_DEGREE = 111_195
WATER_LEVEL = 12
WATER_SAMPLES = 257
WET_CLASSES = (1, 2, 3)
MARGIN_DEGREES = 0.0005
LARGEST_WIDTH_OVER_DEFAULT = 3.0
UNLISTED_WIDTH_M = 7.0
STREET_WIDTHS_M = {
    "motorway": 11.0, "trunk": 11.0, "primary": 10.0, "secondary": 9.0, "tertiary": 8.0,
    "motorway_link": 6.0, "trunk_link": 6.0, "primary_link": 5.5, "secondary_link": 5.5, "tertiary_link": 5.5,
    "living_street": 5.0, "pedestrian": 5.0, "service": 4.5, "track": 3.5, "cycleway": 2.5, "path": 1.5,
}


def read_tile(folder: Path, x: int, y: int) -> dict:
    path = folder / str(x) / f"{y}.bin"
    return json.loads(zlib.decompress(path.read_bytes())) if path.exists() else {}


def street_area(street: dict) -> shapely.Geometry | None:
    if street["tunnel"] or len(street["points"]) < 2:
        return None
    return LineString(street["points"]).buffer(street_width(street) / 2 / METRES_PER_DEGREE, quad_segs=2)


def street_width(street: dict) -> float:
    default = STREET_WIDTHS_M.get(street["class"], UNLISTED_WIDTH_M)
    width = street["width"]
    if width is None or not 0 < width <= default * LARGEST_WIDTH_OVER_DEFAULT:
        return default
    return width


def obstacle_shapes(region: str, x: int, y: int, columns: int, rows: int) -> list[shapely.Geometry]:
    regional = REGIONS_DIR / region
    west, south, east, north = tile_bounds(x, y, columns, rows)
    area = shapely.box(west - MARGIN_DEGREES, south - MARGIN_DEGREES, east + MARGIN_DEGREES, north + MARGIN_DEGREES)
    shapes = []
    for tile_x in range(x - 1, x + columns + 1):
        for tile_y in range(y - 1, y + rows + 1):
            shapes += [
                Polygon(item["rings"][0], item["rings"][1:])
                for item in read_tile(regional / "buildings", tile_x, tile_y).get("buildings", ())
            ]
            shapes += [
                street_area(item) for item in read_tile(regional / "streets", tile_x, tile_y).get("streets", ())
            ]
            shapes += [
                Polygon(item["rings"][0], item["rings"][1:])
                for item in read_tile(regional / "rivers" / str(LEVEL), tile_x, tile_y).get("areas", ())
            ]
    shapes = np.array([shape for shape in shapes if shape is not None], dtype=object)
    return shapes[shapely.intersects(shapes, area)].tolist() if len(shapes) else []


def obstacle_mask(region: str, x: int, y: int, columns: int, rows: int, samples: int) -> np.ndarray:
    size = rows * samples, columns * samples
    shapes = obstacle_shapes(region, x, y, columns, rows)
    if not shapes:
        return np.zeros(size, bool)
    transform = from_bounds(*tile_bounds(x, y, columns, rows), size[1], size[0])
    return rasterize(shapes, out_shape=size, transform=transform, all_touched=True, dtype=np.uint8).astype(bool)


def water_mask(region: str, x: int, y: int, columns: int, rows: int, samples: int) -> np.ndarray:
    folder = REGIONS_DIR / region / "water" / str(WATER_LEVEL)
    scale = 2 ** (LEVEL - WATER_LEVEL)
    column_positions = (x + (np.arange(columns * samples) + 0.5) / samples) / scale
    row_positions = (y + (np.arange(rows * samples) + 0.5) / samples) / scale
    result = np.ones((len(row_positions), len(column_positions)), bool)
    for tile_x in np.unique(np.floor(column_positions).astype(int)).tolist():
        for tile_y in np.unique(np.floor(row_positions).astype(int)).tolist():
            path = folder / str(tile_x) / f"{tile_y}.bin"
            if not path.exists():
                continue
            classes = np.frombuffer(zlib.decompress(path.read_bytes()), np.uint8).reshape(WATER_SAMPLES, WATER_SAMPLES)
            in_columns = np.floor(column_positions) == tile_x
            in_rows = np.floor(row_positions) == tile_y
            nearest = [
                np.rint((positions - math.floor(positions[0])) * (WATER_SAMPLES - 1)).astype(int)
                for positions in (row_positions[in_rows], column_positions[in_columns])
            ]
            result[np.ix_(in_rows, in_columns)] = np.isin(classes[np.ix_(*nearest)], WET_CLASSES)
    return result
