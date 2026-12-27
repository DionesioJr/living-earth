import json
import math

import numpy as np
import shapely
from rasterio.features import rasterize
from rasterio.transform import from_bounds

from obstacles import METRES_PER_DEGREE, read_tile, street_width
from regions import LEVEL, REGIONS_DIR, TILE_DEGREES, tile_bounds

TRUNK_SPREAD_CELLS = 0.45
TRUNK_ALLOWED_INSIDE_M = 0.3
LANE_WIDTH_M = 2.7
MOST_LANES = 7
NOT_CARRIAGEWAYS = ("path", "cycleway", "pedestrian", "track")
CELLS = 256
DIRECTIONS = 24
PALM_REACHES_M = tuple(0.5 * step for step in range(1, 21))
NEAR_PALM_M = 150.0


def carriageway_width(street: dict) -> float:
    width = street_width(street)
    lanes = street.get("marks", {}).get("lanes") or 0
    if street.get("width") or not 0 < lanes <= MOST_LANES or (not street["oneway"] and lanes % 2):
        return width
    return max(width, lanes * LANE_WIDTH_M)


def carriageways(region: str, x: int, y: int, columns: int, rows: int) -> list[dict]:
    folder = REGIONS_DIR / region / "streets"
    return [
        street
        for tile_x in range(x - 1, x + columns + 1)
        for tile_y in range(y - 1, y + rows + 1)
        for street in read_tile(folder, tile_x, tile_y).get("streets", ())
        if not street["tunnel"] and not street["bridge"] and street.get("layer", 0) == 0
        and street["class"] not in NOT_CARRIAGEWAYS and len(street["points"]) > 1
    ]


def trunk_free_areas(streets: list[dict]) -> np.ndarray:
    segments, reaches = [], []
    for street in streets:
        points = street["points"]
        segments += zip(points, points[1:])
        reaches += [max(carriageway_width(street) / 2 - TRUNK_ALLOWED_INSIDE_M, 0.0)] * (len(points) - 1)
    ends = np.array(segments, float)
    spread = TRUNK_SPREAD_CELLS * TILE_DEGREES / CELLS
    corners = np.array([(-spread, -spread), (-spread, spread), (spread, -spread), (spread, spread)])
    around = (ends[:, :, None, :] + corners[None, None, :, :]).reshape(len(ends), 8, 2)
    clouds = shapely.multipoints(around.reshape(-1, 2), indices=np.repeat(np.arange(len(ends)), 8))
    return shapely.buffer(shapely.convex_hull(clouds), np.array(reaches) / METRES_PER_DEGREE, quad_segs=2)


def carriageway_mask(region: str, x: int, y: int, columns: int, rows: int) -> np.ndarray:
    size = rows * CELLS, columns * CELLS
    streets = carriageways(region, x, y, columns, rows)
    if not streets:
        return np.zeros(size, bool)
    transform = from_bounds(*tile_bounds(x, y, columns, rows), size[1], size[0])
    return rasterize(trunk_free_areas(streets), out_shape=size, transform=transform, dtype=np.uint8).astype(bool)


def depths(spots: np.ndarray, starts: np.ndarray, ends: np.ndarray, halves: np.ndarray) -> np.ndarray:
    if not len(halves):
        return np.full(len(spots), -np.inf)
    steps = ends - starts
    offsets = spots[:, None, :] - starts
    share = np.clip((offsets * steps).sum(axis=2) / np.maximum((steps**2).sum(axis=1), 1e-9), 0, 1)
    apart = offsets - steps * share[:, :, None]
    return (halves - np.hypot(apart[:, :, 0], apart[:, :, 1])).max(axis=1)


def off_the_road(palm: dict, streets: list[dict]) -> dict | None:
    scale = np.array([METRES_PER_DEGREE * math.cos(math.radians(palm["latitude"])), METRES_PER_DEGREE])
    spot = np.array([palm["longitude"], palm["latitude"]]) * scale
    starts, ends, halves = [], [], []
    for street in streets:
        points = np.array(street["points"]) * scale
        near = np.abs(points - spot).min(axis=0).max() < NEAR_PALM_M
        if not near:
            continue
        starts += list(points[:-1])
        ends += list(points[1:])
        halves += [carriageway_width(street) / 2] * (len(points) - 1)
    starts, ends, halves = np.array(starts).reshape(-1, 2), np.array(ends).reshape(-1, 2), np.array(halves)
    if depths(spot[None, :], starts, ends, halves)[0] <= TRUNK_ALLOWED_INSIDE_M:
        return palm
    angles = np.linspace(0, 2 * math.pi, DIRECTIONS, endpoint=False)
    around = np.stack([np.cos(angles), np.sin(angles)], axis=1)
    candidates = np.concatenate([spot + around * radius for radius in PALM_REACHES_M])
    free = np.flatnonzero(depths(candidates, starts, ends, halves) <= 0)
    if not len(free):
        return None
    longitude, latitude = np.round(candidates[free[0]] / scale, 7).tolist()
    return palm | {"longitude": longitude, "latitude": latitude}


def clear_palms(region: str, content: dict) -> tuple[dict, int, int]:
    kept, moved, dropped = [], 0, 0
    loaded: dict[tuple[int, int], list] = {}
    for palm in content["palms"]:
        key = (math.floor((palm["longitude"] + 180) / TILE_DEGREES), math.floor((90 - palm["latitude"]) / TILE_DEGREES))
        if key not in loaded:
            loaded[key] = carriageways(region, *key, 1, 1)
        placed = off_the_road(palm, loaded[key])
        if placed is None:
            dropped += 1
            continue
        moved += placed is not palm
        kept.append(placed)
    return content | {"palms": kept}, moved, dropped
