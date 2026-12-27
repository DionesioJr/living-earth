import json
import math
import os
import zlib
from concurrent.futures import ProcessPoolExecutor
from functools import lru_cache
from pathlib import Path

import numpy as np
import shapely

from profile_network import METRES_PER_DEGREE_EAST, METRES_PER_DEGREE_NORTH

TILE_DEGREES = 180 / 2**14
SCALE = np.array([METRES_PER_DEGREE_EAST, METRES_PER_DEGREE_NORTH])
PASSAGE_HEIGHT_M = 2.5
REACH_M = 30.0
WORKERS = min(4, os.cpu_count() or 1)
FEWEST_FOR_WORKERS = 2000
CHUNK = 200


def to_metres(points: list) -> np.ndarray:
    return np.asarray(points, float) * SCALE


def to_degrees(points: np.ndarray) -> list[tuple]:
    return [tuple(point) for point in np.round(points / SCALE, 7).tolist()]


def stations(line: np.ndarray, step: float, margin: float = 0.0) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    steps = np.hypot(*np.diff(line, axis=0).T)
    walked = np.concatenate([[0.0], np.cumsum(steps)])
    length = walked[-1]
    margin = min(margin, length * 0.25)
    count = max(1, math.ceil((length - 2 * margin) / step))
    along = margin + (np.arange(count) + 0.5) * (length - 2 * margin) / count
    segment = np.clip(np.searchsorted(walked, along, side="right") - 1, 0, len(line) - 2)
    share = (along - walked[segment]) / np.maximum(steps[segment], 1e-9)
    points = line[segment] + (line[segment + 1] - line[segment]) * share[:, None]
    tangent = (line[segment + 1] - line[segment]) / np.maximum(steps[segment], 1e-9)[:, None]
    return points, np.stack([-tangent[:, 1], tangent[:, 0]], axis=1), along


def spatial_order(pieces: list[dict]) -> list[int]:
    def cell(number: int) -> tuple:
        longitude, latitude = pieces[number]["points"][0]
        return int((longitude + 180) // (4 * TILE_DEGREES)), int((90 - latitude) // TILE_DEGREES)

    return sorted(range(len(pieces)), key=cell)


def ray_crossings(origins: np.ndarray, rays: np.ndarray, starts: np.ndarray, ends: np.ndarray):
    edges = ends - starts
    offsets = starts - origins
    area = rays[:, 0] * edges[:, 1] - rays[:, 1] * edges[:, 0]
    with np.errstate(divide="ignore", invalid="ignore"):
        along_ray = (offsets[:, 0] * edges[:, 1] - offsets[:, 1] * edges[:, 0]) / area
        along_edge = (offsets[:, 0] * rays[:, 1] - offsets[:, 1] * rays[:, 0]) / area
    crosses = (area != 0) & (along_ray >= 0) & (along_ray <= 1) & (along_edge >= 0) & (along_edge < 1)
    return crosses, along_ray, area > 0


def counter_clockwise(corners: np.ndarray) -> np.ndarray:
    x, y = (corners - corners[0]).T
    doubled = np.dot(x[:-1], y[1:]) - np.dot(y[:-1], x[1:])
    return corners if doubled > 0 else corners[::-1]


def start_worker(folder: Path) -> None:
    global worker_fronts
    worker_fronts = Fronts(folder)


def in_worker(task: tuple):
    function, item = task
    return function(item, worker_fronts)


class Fronts:
    def __init__(self, folder: Path):
        self.folder = folder
        self.tile = lru_cache(maxsize=96)(self.load)
        self.block = lru_cache(maxsize=12)(self.join)

    def load(self, x: int, y: int) -> tuple[list, np.ndarray, np.ndarray]:
        path = self.folder / str(x) / f"{y}.bin"
        identities, edges, owners = [], [np.empty((0, 2, 2))], []
        content = json.loads(zlib.decompress(path.read_bytes())) if path.exists() else {}
        for building in content.get("buildings", ()):
            if (building.get("min_height") or 0) > PASSAGE_HEIGHT_M or building.get("kind") == "roof":
                continue
            ring = building["rings"][0]
            if len(ring) < 3:
                continue
            corners = counter_clockwise(to_metres(ring))
            following = np.concatenate([corners[1:], corners[:1]])
            edges.append(np.concatenate([corners[:, None, :], following[:, None, :]], axis=1))
            owners += [len(identities)] * len(corners)
            identities.append(building["id"])
        return identities, np.concatenate(edges), np.array(owners, int)

    def join(self, west: int, north: int, east: int, south: int):
        identities, edges, owners = [], [], []
        for x in range(west, east + 1):
            for y in range(north, south + 1):
                found, segments, owner = self.tile(x, y)
                edges.append(segments)
                owners.append(owner + len(identities))
                identities += found
        segments = np.concatenate(edges)
        tree = shapely.STRtree(shapely.linestrings(segments)) if len(segments) else None
        return identities, segments, np.concatenate(owners), tree

    def map(self, function, items: list) -> list:
        if len(items) < FEWEST_FOR_WORKERS or WORKERS == 1:
            return [function(item, self) for item in items]
        with ProcessPoolExecutor(WORKERS, initializer=start_worker, initargs=(self.folder,)) as pool:
            return list(pool.map(in_worker, [(function, item) for item in items], chunksize=CHUNK))

    def around(self, line: np.ndarray):
        low = (line.min(axis=0) - REACH_M) / SCALE
        high = (line.max(axis=0) + REACH_M) / SCALE
        west, east = (math.floor((value + 180) / TILE_DEGREES) for value in (low[0], high[0]))
        north, south = (math.floor((90 - value) / TILE_DEGREES) for value in (high[1], low[1]))
        return self.block(west, north, east, south)

    def cast(self, line: np.ndarray, origins: np.ndarray, directions: np.ndarray,
             reach: float = REACH_M) -> tuple[np.ndarray, list]:
        identities, segments, owners, tree = self.around(line)
        distances = np.full(len(origins), np.inf)
        hits: list = [None] * len(origins)
        if tree is None:
            return distances, hits
        vectors = directions * reach
        rays = np.empty((len(origins), 2, 2))
        rays[:, 0], rays[:, 1] = origins, origins + vectors
        ray, edge = tree.query(shapely.linestrings(rays))
        crosses, share, leaving = ray_crossings(origins[ray], vectors[ray], segments[edge, 0], segments[edge, 1])
        ray, share, leaving, owner = ray[crosses], share[crosses], leaving[crosses], owners[edge[crosses]]
        order = np.lexsort((share, owner, ray))
        ray, share, leaving, owner = ray[order], share[order], leaving[order], owner[order]
        first = np.ones(len(ray), bool)
        first[1:] = (ray[1:] != ray[:-1]) | (owner[1:] != owner[:-1])
        ray, owner = ray[first], owner[first]
        reached = np.where(leaving[first], 0.0, share[first] * reach)
        for number in np.argsort(reached, kind="stable"):
            index = ray[number]
            if hits[index] is None:
                distances[index] = reached[number]
                hits[index] = identities[owner[number]]
        return distances, hits

    def sides(self, line: np.ndarray, points: np.ndarray, normals: np.ndarray):
        return self.cast(line, points, normals), self.cast(line, points, -normals)
