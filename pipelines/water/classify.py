# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "scipy>=1.14"]
# ///
import time
import zlib
from concurrent.futures import ThreadPoolExecutor

import numpy as np
import rasterio
from rasterio.windows import Window
from scipy import ndimage

from paths import CLASSIFIED, ELEVATION, TYPE_IDENTIFIER
from sources import GEBCO_CELLS_PER_DEGREE, GEBCO_COLUMNS, GEBCO_ROWS, LAND, OCEAN, UNKNOWN, WORKERS, open_gebco, read_gebco

STRIP_ROWS = 480
TYPE_IDENTIFIER_LAND = 0
ANTARCTIC_FIRST_ROW = (90 + 60) * GEBCO_CELLS_PER_DEGREE
EIGHT_NEIGHBOURS = np.ones((3, 3), bool)


def label(strip: bytes) -> tuple[np.ndarray, int]:
    mask = np.unpackbits(np.frombuffer(zlib.decompress(strip), np.uint8)).reshape(STRIP_ROWS, GEBCO_COLUMNS)
    return ndimage.label(mask, EIGHT_NEIGHBOURS)


def touching_pairs(first: np.ndarray, second: np.ndarray, wraps: bool) -> np.ndarray:
    pairs = []
    for shift in (-1, 0, 1):
        moved = np.roll(second, shift)
        touching = (first > 0) & (moved > 0)
        if shift and not wraps:
            touching[0 if shift == 1 else -1] = False
        pairs.append(np.stack([first[touching], moved[touching]], axis=1))
    return np.unique(np.concatenate(pairs), axis=0)


def read_water_strips() -> list[bytes]:
    identifiers, elevations = open_gebco(TYPE_IDENTIFIER), open_gebco(ELEVATION)

    def read(first_row: int) -> bytes:
        water = read_gebco(identifiers, first_row, STRIP_ROWS) != TYPE_IDENTIFIER_LAND
        if first_row >= ANTARCTIC_FIRST_ROW:
            water &= read_gebco(elevations, first_row, STRIP_ROWS) <= 0
        return zlib.compress(np.packbits(water).tobytes(), 1)

    half = GEBCO_ROWS // 2
    with ThreadPoolExecutor(WORKERS) as pool:
        halves = pool.map(
            lambda start: [read(row) for row in range(start, start + half, STRIP_ROWS)], (0, half)
        )
        return [strip for group in halves for strip in group]


def find_ocean(strips: list[bytes]) -> tuple[np.ndarray, list[int]]:
    parents, sizes, offsets = [0], [0], []

    def root(node: int) -> int:
        while parents[node] != node:
            parents[node] = parents[parents[node]]
            node = parents[node]
        return node

    def join(pairs: np.ndarray) -> None:
        for first, second in pairs.tolist():
            first, second = root(first), root(second)
            if first != second:
                parents[second] = first
                sizes[first] += sizes[second]

    previous_row = np.zeros(GEBCO_COLUMNS, np.int64)
    for strip in strips:
        labels, count = label(strip)
        offset = len(parents) - 1
        offsets.append(offset)
        parents.extend(range(offset + 1, offset + 1 + count))
        sizes.extend(np.bincount(labels.ravel(), minlength=count + 1)[1:].tolist())

        def globally(values: np.ndarray) -> np.ndarray:
            return np.where(values > 0, values.astype(np.int64) + offset, 0)

        join(touching_pairs(globally(labels[0]), previous_row, True))
        join(touching_pairs(globally(labels[:, 0]), globally(labels[:, -1]), False))
        previous_row = globally(labels[-1])

    roots = np.array([root(node) for node in range(len(parents))])
    ocean = max(range(1, len(parents)), key=lambda node: sizes[node] if roots[node] == node else 0)
    total = sum(sizes[node] for node in np.unique(roots).tolist())
    print(
        f"Corpos de água conectados: {len(np.unique(roots)) - 1}, oceano com {sizes[ocean]} células, "
        f"{total - sizes[ocean]} células isoladas do oceano marcadas como desconhecidas",
        flush=True,
    )
    return roots == ocean, offsets


def write_classes(strips: list[bytes], is_ocean: np.ndarray, offsets: list[int]) -> None:
    temporary = CLASSIFIED.with_name("partial_" + CLASSIFIED.name)
    profile = {
        "driver": "GTiff",
        "height": GEBCO_ROWS,
        "width": GEBCO_COLUMNS,
        "count": 1,
        "dtype": "uint8",
        "crs": "EPSG:4326",
        "transform": rasterio.transform.from_origin(-180, 90, 1 / GEBCO_CELLS_PER_DEGREE, 1 / GEBCO_CELLS_PER_DEGREE),
        "tiled": True,
        "blockxsize": STRIP_ROWS,
        "blockysize": STRIP_ROWS,
        "compress": "deflate",
        "zlevel": 1,
    }
    with rasterio.open(temporary, "w", **profile) as dataset:
        for index, (strip, offset) in enumerate(zip(strips, offsets)):
            labels, count = label(strip)
            classes = np.empty(count + 1, np.uint8)
            classes[0] = LAND
            classes[1:] = np.where(is_ocean[offset + 1 : offset + 1 + count], OCEAN, UNKNOWN)
            dataset.write(classes[labels], 1, window=Window(0, index * STRIP_ROWS, GEBCO_COLUMNS, STRIP_ROWS))
    temporary.replace(CLASSIFIED)


def main() -> None:
    started = time.monotonic()
    with rasterio.Env(GDAL_CACHEMAX=64):
        strips = read_water_strips()
        print(f"Fontes lidas em {time.monotonic() - started:.0f} s", flush=True)
        write_classes(strips, *find_ocean(strips))
    print(f"Classes gravadas em {CLASSIFIED} ({time.monotonic() - started:.0f} s)", flush=True)


if __name__ == "__main__":
    main()
