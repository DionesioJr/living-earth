# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "scipy>=1.14"]
# ///
import argparse
import json
import math
import shutil
import zlib
from collections import Counter
from pathlib import Path

import numpy as np
from rasterio.features import rasterize
from rasterio.transform import Affine
from scipy.ndimage import binary_dilation, distance_transform_edt, find_objects, label

from build import (
    LAND,
    LONGITUDE_SCALE,
    MAX_LEVEL,
    METERS_PER_DEGREE,
    MIN_LEVEL,
    NODE_DEGREES,
    OUTPUT,
    SURFACE,
    TILE_CELLS,
    WATER,
    read_tile,
    regional,
)
from ground_sources import read_city_limits

BUILDINGS = OUTPUT.parent / "buildings"
CELLS_FILE = "false_hill_cells.bin"
NODE_M = NODE_DEGREES * METERS_PER_DEGREE
LARGE_AREA_M2 = 1500
GROUPING_NODES = 2
RING_NODES = (4, 12)
INNER_NODES = (3, 5)
SMEAR_NODES = 3
FULL_NODES, NONE_NODES = 2.0, 4.5
FEWEST_RING_NODES = 60
ABOVE_GROUND_WEIGHT = 0.6
FIT_ROUNDS = 25
SMALLEST_EXCESS_M = 3.0
LARGEST_EXCESS_M = 30.0
LARGEST_RING_SPREAD_M = 3.0
RING_SPREAD_PERCENTILE = 60
LARGEST_INNER_EXCESS_M = 3.0
LARGEST_SLOPE = 0.08
KEPT_EXCESS_M = 1.0
ALLOWANCE_M = 2.0
LOWEST_LAND_M = 1.0


def outline_area(ring: np.ndarray) -> float:
    x = ring[:, 0] * METERS_PER_DEGREE * LONGITUDE_SCALE
    y = ring[:, 1] * METERS_PER_DEGREE
    return abs(float(np.dot(x, np.roll(y, -1)) - np.dot(y, np.roll(x, -1)))) / 2


def read_outlines() -> tuple[list[dict], list[dict]]:
    every, large = [], []
    for path in sorted(BUILDINGS.glob("*/*.bin")):
        for building in json.loads(zlib.decompress(path.read_bytes()))["buildings"]:
            ring = building["rings"][0]
            if len(ring) < 3 or building.get("min_height") is not None:
                continue
            shape = {"type": "Polygon", "coordinates": [ring]}
            every.append(shape)
            points = np.array(ring) - ring[0]
            if outline_area(points) >= LARGE_AREA_M2:
                large.append(shape)
    return every, large


def region_nodes() -> tuple[np.ndarray, np.ndarray]:
    columns, rows = regional.tile_range(SURFACE, MIN_LEVEL)
    cells = TILE_CELLS * 2 ** (MAX_LEVEL - MIN_LEVEL)
    margin = regional.MAX_LEVEL_MARGIN
    return (
        np.arange(rows.start * cells - margin, rows.stop * cells + margin + 1),
        np.arange(columns.start * cells - margin, columns.stop * cells + margin + 1),
    )


def level_tiles(level: int) -> tuple[range, range, int, int]:
    columns, rows = regional.tile_range(SURFACE, level)
    first_columns, first_rows = regional.tile_range(SURFACE, MIN_LEVEL)
    scale = 2 ** (level - MIN_LEVEL)
    return columns, rows, first_columns.start * scale, first_rows.start * scale


def read_region(folder: Path, kind: str, margin: int, shape: tuple[int, int]) -> np.ndarray:
    values = np.zeros(shape, kind)
    columns, rows, first_column, first_row = level_tiles(MAX_LEVEL)
    for x in columns:
        for y in rows:
            top, left = (y - first_row) * TILE_CELLS + margin, (x - first_column) * TILE_CELLS + margin
            values[top : top + TILE_CELLS + 1, left : left + TILE_CELLS + 1] = read_tile(folder, kind, MAX_LEVEL, x, y)
    return values


def burn(shapes: list[dict], rows: np.ndarray, columns: np.ndarray) -> np.ndarray:
    west, north = (columns[0] - 0.5) * NODE_DEGREES - 180, 90 - (rows[0] - 0.5) * NODE_DEGREES
    transform = Affine(NODE_DEGREES, 0, west, 0, -NODE_DEGREES, north)
    return rasterize(shapes, (rows.size, columns.size), transform=transform, all_touched=True, dtype="uint8")


def fit_ground(points: np.ndarray, heights: np.ndarray) -> np.ndarray:
    design = np.column_stack([points, np.ones(len(points))])
    weights = np.ones(len(points))
    for _ in range(FIT_ROUNDS):
        root = np.sqrt(weights)
        plane = np.linalg.lstsq(design * root[:, None], heights * root, rcond=None)[0]
        residual = heights - design @ plane
        weights = np.where(residual > 0, ABOVE_GROUND_WEIGHT, 1 - ABOVE_GROUND_WEIGHT) / np.maximum(np.abs(residual), 0.25)
    return plane


def listed_cells(folder: Path) -> np.ndarray:
    if "false_hills" not in json.loads((folder / "metadata.json").read_text()):
        return np.zeros((0, 3), int)
    return np.frombuffer(zlib.decompress((folder / CELLS_FILE).read_bytes()), "<i4").reshape(-1, 3)


def without_lowering(values: np.ndarray, cells: np.ndarray, rows: np.ndarray, columns: np.ndarray) -> np.ndarray:
    row, column = cells[:, 0] - rows[0], cells[:, 1] - columns[0]
    inside = (row >= 0) & (row < rows.size) & (column >= 0) & (column < columns.size)
    restored = values.copy()
    restored[row[inside], column[inside]] -= cells[inside, 2].astype(values.dtype)
    return restored


def block_lowering(
    height: np.ndarray, footprint: np.ndarray, every: np.ndarray, smeared: np.ndarray, dry: np.ndarray
) -> tuple[str, np.ndarray | None]:
    distance = distance_transform_edt(~footprint)
    ring = (distance >= RING_NODES[0]) & (distance <= RING_NODES[1]) & dry & ~smeared
    open_ring = ring & ~every
    if np.count_nonzero(open_ring) >= FEWEST_RING_NODES:
        ring = open_ring
    if np.count_nonzero(ring) < FEWEST_RING_NODES:
        return "sem terreno livre em volta", None
    rows, columns = np.nonzero(ring)
    plane = fit_ground(np.column_stack([columns, rows]).astype(float), height[ring].astype(float))
    grid_rows, grid_columns = np.indices(height.shape)
    expected = plane[0] * grid_columns + plane[1] * grid_rows + plane[2]
    excess = height - expected
    under = footprint & dry
    if not under.any() or np.percentile(excess[under], 75) < SMALLEST_EXCESS_M:
        return "sem volume sob o prédio", None
    if excess[under].max() > LARGEST_EXCESS_M:
        return "alto demais para ser prédio", None
    if math.hypot(plane[0], plane[1]) / NODE_M > LARGEST_SLOPE:
        return "terreno em volta inclinado", None
    if np.percentile(np.abs(excess[ring]), RING_SPREAD_PERCENTILE) > LARGEST_RING_SPREAD_M:
        return "terreno em volta irregular", None
    inner = (distance >= INNER_NODES[0]) & (distance <= INNER_NODES[1]) & dry & ~smeared
    if inner.any() and np.median(excess[inner]) > LARGEST_INNER_EXCESS_M:
        return "morro continua além do prédio", None
    weight = np.clip((NONE_NODES - distance) / (NONE_NODES - FULL_NODES), 0, 1)
    over = height - np.maximum(expected + ALLOWANCE_M, np.minimum(height, LOWEST_LAND_M))
    delta = np.where((over > KEPT_EXCESS_M) & dry, -weight * over, 0)
    return "corrigido", np.rint(delta).astype(np.float32)


def lowering(height: np.ndarray, every: np.ndarray, large: np.ndarray, dry: np.ndarray) -> tuple[np.ndarray, list]:
    labels, count = label(binary_dilation(large, iterations=GROUPING_NODES))
    smeared = binary_dilation(large, iterations=SMEAR_NODES)
    delta = np.zeros(height.shape, np.float32)
    outcomes, blocks = Counter(), []
    pad = RING_NODES[1] + 1
    for number, found in enumerate(find_objects(labels), 1):
        window = tuple(
            slice(max(side.start - pad, 0), min(side.stop + pad, size)) for side, size in zip(found, height.shape)
        )
        footprint = (labels[window] == number) & large[window]
        outcome, change = block_lowering(height[window], footprint, every[window], smeared[window], dry[window])
        outcomes[outcome] += 1
        if change is None or not change.any():
            continue
        delta[window] = np.minimum(delta[window], change)
        rows, columns = np.nonzero(change)
        blocks.append(
            (window[0].start + rows.mean(), window[1].start + columns.mean(), rows.size, float(-change.min()))
        )
    print(f"{count} blocos de prédios grandes: " + ", ".join(f"{name} {total}" for name, total in outcomes.items()))
    return delta, blocks


def rewrite_levels(folder: Path, heights: np.ndarray, delta: np.ndarray) -> dict[str, int]:
    margin, changed = regional.MAX_LEVEL_MARGIN, {}
    for level in range(MAX_LEVEL, MIN_LEVEL - 1, -1):
        columns, rows, first_column, first_row = level_tiles(level)
        for x in columns:
            for y in rows:
                top, left = (y - first_row) * TILE_CELLS + margin, (x - first_column) * TILE_CELLS + margin
                part = delta[top : top + TILE_CELLS + 1, left : left + TILE_CELLS + 1]
                if not part.any():
                    continue
                tile = read_tile(folder, "<i2", level, x, y)
                fine = heights[top : top + TILE_CELLS + 1, left : left + TILE_CELLS + 1]
                lowered = np.where(part != 0, np.rint(fine), tile).astype("<i2")
                (folder / f"{level}/{x}/{y}.bin").write_bytes(zlib.compress(lowered.tobytes(), 6))
        changed[str(level)] = int(np.count_nonzero(delta))
        if level > MIN_LEVEL:
            heights, delta = regional.coarsen(heights), regional.coarsen(delta)
            margin = margin // 2 - 1
    return changed


def publish_metadata(folder: Path, changed: dict, blocks: list, rows: np.ndarray, columns: np.ndarray) -> None:
    path = folder / "metadata.json"
    metadata = json.loads(path.read_text())
    metadata["source"] += (
        "; false hills left by large buildings in the surface model removed with the ground around each block"
    )
    metadata["false_hills"] = {
        "smallest_building_m2": LARGE_AREA_M2,
        "cells_by_level": changed,
        "cells_file": CELLS_FILE,
        "blocks_columns": ["latitude", "longitude", "cells", "largest_lowering_m"],
        "blocks": [
            [
                round(90 - (rows[0] + row) * NODE_DEGREES, 5),
                round((columns[0] + column) * NODE_DEGREES - 180, 5),
                cells,
                lowest,
            ]
            for row, column, cells, lowest in blocks
        ],
    }
    path.write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path, default=OUTPUT, help="pasta do relevo corrigido")
    output = parser.parse_args().output
    if "false_hills" in json.loads((OUTPUT / "metadata.json").read_text()):
        raise SystemExit("O relevo já foi corrigido. Rode terrain/ground/build.py antes.")
    every_outline, large_outline = read_outlines()
    print(f"{len(every_outline)} contornos, {len(large_outline)} grandes", flush=True)
    rows, columns = region_nodes()
    margin, shape = regional.MAX_LEVEL_MARGIN, (rows.size, columns.size)
    height = read_region(OUTPUT, "<i2", margin, shape)
    every = burn(every_outline, rows, columns).astype(bool)
    large = burn(large_outline, rows, columns).astype(bool)
    del every_outline, large_outline
    surveyed = burn(read_city_limits(), rows, columns).astype(bool)
    water = read_region(WATER, "u1", margin, shape)
    dry = (height > 0) & (water == LAND) & ~surveyed
    del water, surveyed
    delta, blocks = lowering(height, every, large, dry)
    temporary = output.with_name(output.name + ".tmp")
    if temporary.exists():
        shutil.rmtree(temporary)
    shutil.copytree(OUTPUT, temporary, copy_function=shutil.copyfile)
    changed = rewrite_levels(temporary, height.astype(np.float32) + delta, delta)
    cells = np.nonzero(delta)
    listed = np.column_stack([rows[cells[0]], columns[cells[1]], delta[cells]]).astype("<i4")
    (temporary / CELLS_FILE).write_bytes(zlib.compress(listed.tobytes(), 9))
    publish_metadata(temporary, changed, blocks, rows, columns)
    if output.exists():
        shutil.rmtree(output)
    temporary.rename(output)
    print(f"{len(listed)} pontos rebaixados em {len(blocks)} blocos, publicado em {output}", flush=True)


if __name__ == "__main__":
    main()
