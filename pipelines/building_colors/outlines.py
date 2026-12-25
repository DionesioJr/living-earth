import json
import zlib

import numpy
import shapely
from affine import Affine
from pyproj import Transformer
from rasterio.features import rasterize

from scenes import CRS, TILE_DEGREES, buildings_path

TO_METRES = Transformer.from_crs("EPSG:4326", CRS, always_xy=True)
CELL_M = 1.0


def tiles_of(region: str) -> list[tuple[int, int]]:
    return sorted((int(path.parent.name), int(path.stem)) for path in buildings_path(region).glob("*/*.bin"))


def read_buildings(region: str, tile: tuple[int, int]) -> list[dict]:
    path = buildings_path(region) / str(tile[0]) / f"{tile[1]}.bin"
    return json.loads(zlib.decompress(path.read_bytes()))["buildings"]


def polygons_of(buildings: list[dict]) -> numpy.ndarray:
    polygons = numpy.array([shapely.Polygon(b["rings"][0], b["rings"][1:]) for b in buildings], dtype=object)
    return shapely.transform(polygons, lambda points: numpy.column_stack(TO_METRES.transform(points[:, 0], points[:, 1])))


def tile_center(tile: tuple[int, int]) -> tuple[float, float]:
    return TO_METRES.transform((tile[0] + 0.5) * TILE_DEGREES - 180, 90 - (tile[1] + 0.5) * TILE_DEGREES)


def cells_per_pixel(transform: Affine) -> int:
    return round(transform.a / CELL_M)


def labels(polygons: numpy.ndarray, transform: Affine, shape: tuple[int, int], edge_m: float) -> numpy.ndarray:
    inner = shapely.buffer(polygons, -edge_m)
    shapes = [(shape_, index + 1) for index, shape_ in enumerate(inner) if not shape_.is_empty]
    cells = cells_per_pixel(transform)
    size = shape[0] * cells, shape[1] * cells
    if not shapes:
        return numpy.zeros(size, dtype=numpy.int32)
    return rasterize(shapes, size, transform=transform * Affine.scale(1 / cells), dtype="int32")

