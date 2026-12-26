import json
import zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from scipy import sparse

from profile_network import FILE_THREADS
from profile_solve import solve_symmetric

LEVEL = 12
CELLS = 256
SAMPLES = CELLS + 1
TILE_DEGREES = 180 / 2**LEVEL
UNSURVEYED_WATER_BED_M = -2
LOWEST_SHORE_M = 2
SHORE_CELLS = 8
OCEAN = 1
FRESH_WATER = (1, 2, 3)
KEPT_DELTA_M = 0.03
STIFFNESS = 0.04
LARGEST_DELTA_M = 8.0
SAMPLE_SPACING_M = 19.0
RECORD = np.dtype([("index", "<u4"), ("centimetres", "<i2")])


class Terrain:
    def __init__(self, folder: Path, water: Path, longitude: np.ndarray, latitude: np.ndarray):
        columns = (longitude + 180) / TILE_DEGREES
        rows = (90 - latitude) / TILE_DEGREES
        self.west = int(columns.min()) - 1
        self.north = int(rows.min()) - 1
        width = int(columns.max()) + 2 - self.west
        height = int(rows.max()) + 2 - self.north
        self.heights = np.zeros((height * CELLS + 1, width * CELLS + 1), np.float64)
        self.present = []
        cells = [(x, y) for y in range(self.north, self.north + height) for x in range(self.west, self.west + width)]
        with ThreadPoolExecutor(FILE_THREADS) as threads:
            for found in threads.map(lambda cell: read_tile(folder, water, *cell), cells):
                if found:
                    self.load(*found)

    def load(self, x: int, y: int, content: bytes, mask: bytes | None) -> None:
        samples = np.frombuffer(zlib.decompress(content), "<i2").reshape(SAMPLES, SAMPLES).astype(np.float64)
        if mask:
            samples = lower_and_raise(samples, zlib.decompress(mask))
        top, left = (y - self.north) * CELLS, (x - self.west) * CELLS
        self.heights[top : top + SAMPLES, left : left + SAMPLES] = samples
        self.present.append((x, y))

    def weights(self, longitude: np.ndarray, latitude: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
        column = ((longitude + 180) / TILE_DEGREES - self.west) * CELLS
        row = ((90 - latitude) / TILE_DEGREES - self.north) * CELLS
        left = np.clip(column.astype(np.int64), 0, self.heights.shape[1] - 2)
        top = np.clip(row.astype(np.int64), 0, self.heights.shape[0] - 2)
        u, v = column - left, row - top
        lower = u + v > 1
        width = self.heights.shape[1]
        corner = top * width + left
        first = np.where(lower, corner + width + 1, corner)
        indices = np.stack([first, corner + 1, corner + width], axis=1)
        share_east = np.where(lower, 1 - v, u)
        share_south = np.where(lower, 1 - u, v)
        shares = np.stack([1 - share_east - share_south, share_east, share_south], axis=1)
        return indices, shares

    def sample(self, longitude: np.ndarray, latitude: np.ndarray) -> np.ndarray:
        indices, shares = self.weights(longitude, latitude)
        return (self.heights.ravel()[indices] * shares).sum(axis=1)

    def grade(self, longitude: np.ndarray, latitude: np.ndarray, target: np.ndarray) -> np.ndarray:
        indices, shares = self.weights(longitude, latitude)
        used, columns = np.unique(indices, return_inverse=True)
        rows = np.repeat(np.arange(len(target)), 3)
        matrix = sparse.csr_matrix((shares.ravel(), (rows, columns.ravel())), (len(target), len(used)))
        residual = target - (self.heights.ravel()[indices] * shares).sum(axis=1)
        weight = np.ones(len(target))
        row, column = np.divmod(used, self.heights.shape[1])
        east, south = column * SAMPLE_SPACING_M, row * SAMPLE_SPACING_M
        delta = np.zeros(len(used))
        for _ in range(4):
            scaled = sparse.diags(weight) @ matrix
            normal = scaled.T @ scaled + STIFFNESS * sparse.identity(len(used))
            delta = solve_symmetric(normal, scaled.T @ (weight * residual), east, south, delta)
            covering = matrix @ delta - residual
            weight = np.where(covering > 0.2, weight * 2.0, weight)
        grid = np.zeros(self.heights.size)
        grid[used] = np.clip(delta, -LARGEST_DELTA_M, LARGEST_DELTA_M)
        return grid.reshape(self.heights.shape)

    def publish(self, delta: np.ndarray, output: Path) -> tuple[int, int]:
        written, size = 0, 0
        for x, y in self.present:
            top, left = (y - self.north) * CELLS, (x - self.west) * CELLS
            block = delta[top : top + SAMPLES, left : left + SAMPLES].ravel()
            changed = np.flatnonzero(np.abs(block) > KEPT_DELTA_M)
            if not len(changed):
                continue
            records = np.empty(len(changed), RECORD)
            records["index"] = changed
            records["centimetres"] = np.clip(np.round(block[changed] * 100), -32000, 32000)
            path = output / str(LEVEL) / str(x)
            path.mkdir(parents=True, exist_ok=True)
            content = zlib.compress(records.tobytes(), 9)
            (path / f"{y}.bin").write_bytes(content)
            written += 1
            size += len(content)
        output.mkdir(parents=True, exist_ok=True)
        metadata = {"level": LEVEL, "encoding": "zlib-u32-index-i16-centimetre-delta"}
        (output / "metadata.json").write_text(json.dumps(metadata) + "\n")
        return written, size


def read_tile(folder: Path, water: Path, x: int, y: int) -> tuple[int, int, bytes, bytes | None] | None:
    path = folder / str(LEVEL) / str(x) / f"{y}.bin"
    mask = water / str(LEVEL) / str(x) / f"{y}.bin"
    if not path.is_file():
        return None
    return x, y, path.read_bytes(), mask.read_bytes() if mask.is_file() else None


def lower_and_raise(samples: np.ndarray, mask_bytes: bytes) -> np.ndarray:
    mask = np.frombuffer(mask_bytes, np.uint8).reshape(SAMPLES, SAMPLES)
    samples = np.where(np.isin(mask, FRESH_WATER) & (samples == 0), UNSURVEYED_WATER_BED_M, samples)
    ocean = mask == OCEAN
    near = ocean.copy()
    for shift in range(1, SHORE_CELLS + 1):
        near[shift:, :] |= ocean[:-shift, :]
        near[:-shift, :] |= ocean[shift:, :]
    spread = near.copy()
    for shift in range(1, SHORE_CELLS + 1):
        spread[:, shift:] |= near[:, :-shift]
        spread[:, :-shift] |= near[:, shift:]
    return np.where((mask == 0) & (samples < LOWEST_SHORE_M) & spread, LOWEST_SHORE_M, samples)
