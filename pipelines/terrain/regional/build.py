# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "scipy>=1.14"]
# ///
import json
import math
import sys
import zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

from regions import Region, selected_region
from sources import CELL_PIXELS, read_copernicus, read_gebco, sample, sample_gebco

sys.path.append(str(Path(__file__).resolve().parents[1] / "ground"))

from inland import bare_ground

MIN_LEVEL, MAX_LEVEL = 8, 12
TILE_CELLS = 256
MAX_LEVEL_MARGIN = 30
BAND_ROWS = 512
WORKERS = 2
LAND_SOURCE = "Copernicus DEM GLO-30 (land, surface model, EGM2008)"
SEA_SOURCE = "GEBCO_2026 Grid (sea floor, mean sea level)"
LAND_ATTRIBUTION = (
    "produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 "
    "provided under COPERNICUS by the European Union and ESA; all rights reserved. "
    "The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability "
    "for any use of the Copernicus WorldDEM-30."
)
SEA_ATTRIBUTION = "GEBCO Compilation Group (2026) GEBCO 2026 Grid (doi: 10.5285/4f68d5c7-45eb-f999-e063-7086abc036fa)"
METADATA = {
    "min_level": MIN_LEVEL,
    "max_level": MAX_LEVEL,
    "tile_samples": TILE_CELLS + 1,
    "encoding": "zlib-i16le",
}


def tile_range(region: Region, level: int) -> tuple[range, range]:
    size = 180 / 2**level
    west, south, east, north = region.bounds
    columns = range(math.floor((west + 180) / size), math.ceil((east + 180) / size))
    rows = range(math.floor((90 - north) / size), math.ceil((90 - south) / size))
    return columns, rows


def compose_surface(region: Region) -> np.ndarray:
    heights, land = read_copernicus(region)
    if region.inland:
        inside = bounds_window(region)
        if not land[inside].all():
            print("Há mar na máscara de água dentro dos limites; o fundo fica em 0 m.", flush=True)
        return heights
    latitudes = region.north - np.arange(heights.shape[0]) / CELL_PIXELS
    longitudes = region.west + np.arange(heights.shape[1]) / CELL_PIXELS
    gebco = read_gebco(region)
    for start in range(0, len(latitudes), BAND_ROWS):
        band = np.s_[start : start + BAND_ROWS]
        sea = np.minimum(sample_gebco(gebco, latitudes[band], longitudes), 0)
        heights[band] = np.where(land[band], heights[band], sea)
    return heights


def bounds_window(region: Region) -> tuple[slice, slice]:
    west, south, east, north = region.bounds
    return (
        slice(math.floor((region.north - north) * CELL_PIXELS), math.ceil((region.north - south) * CELL_PIXELS) + 1),
        slice(math.floor((west - region.west) * CELL_PIXELS), math.ceil((east - region.west) * CELL_PIXELS) + 1),
    )


def node_positions(region: Region) -> tuple[np.ndarray, np.ndarray]:
    columns, rows = tile_range(region, MIN_LEVEL)
    cells = TILE_CELLS * 2 ** (MAX_LEVEL - MIN_LEVEL)
    degrees = 180 / (TILE_CELLS * 2**MAX_LEVEL)
    row_nodes = np.arange(rows.start * cells - MAX_LEVEL_MARGIN, rows.stop * cells + MAX_LEVEL_MARGIN + 1)
    column_nodes = np.arange(columns.start * cells - MAX_LEVEL_MARGIN, columns.stop * cells + MAX_LEVEL_MARGIN + 1)
    return 90 - row_nodes * degrees, column_nodes * degrees - 180


def source_nodes(region: Region) -> tuple[np.ndarray, np.ndarray]:
    latitudes, longitudes = node_positions(region)
    return (region.north - latitudes) * CELL_PIXELS, (longitudes - region.west) * CELL_PIXELS


def build_finest(region: Region, surface: np.ndarray) -> np.ndarray:
    source_rows, source_columns = source_nodes(region)
    finest = np.empty((source_rows.size, source_columns.size), np.float32)
    for start in range(0, source_rows.size, BAND_ROWS):
        band = np.s_[start : start + BAND_ROWS]
        finest[band] = sample(surface, source_rows[band], source_columns)
    return finest


def coarsen(fine: np.ndarray) -> np.ndarray:
    rows, columns = ((size - 3) // 2 for size in fine.shape)
    coarse = np.empty((rows, columns), np.float32)
    for start in range(0, rows, BAND_ROWS):
        stop = min(start + BAND_ROWS, rows)
        coarse[start:stop] = coarsen_band(fine[2 * start : 2 * stop + 3])
    return coarse


def coarsen_band(fine: np.ndarray) -> np.ndarray:
    vertical = (fine[1:-2:2] + 2 * fine[2:-1:2] + fine[3::2]) / 4
    return (vertical[:, 1:-2:2] + 2 * vertical[:, 2:-1:2] + vertical[:, 3::2]) / 4


def write_atomically(path: Path, content: bytes) -> None:
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_bytes(content)
    temporary.replace(path)


def publish_level(region: Region, grid: np.ndarray, level: int, margin: int, pool: ThreadPoolExecutor) -> None:
    columns, rows = tile_range(region, level)
    first_columns, first_rows = tile_range(region, MIN_LEVEL)
    scale = 2 ** (level - MIN_LEVEL)

    def publish(tile: tuple[int, int]) -> int:
        x, y = tile
        top = (y - first_rows.start * scale) * TILE_CELLS + margin
        left = (x - first_columns.start * scale) * TILE_CELLS + margin
        samples = np.rint(grid[top : top + TILE_CELLS + 1, left : left + TILE_CELLS + 1]).astype("<i2")
        content = zlib.compress(samples.tobytes(), 6)
        directory = region.output / str(level) / str(x)
        directory.mkdir(parents=True, exist_ok=True)
        write_atomically(directory / f"{y}.bin", content)
        return len(content)

    sizes = list(pool.map(publish, [(x, y) for x in columns for y in rows]))
    print(f"Nível {level}: {len(sizes)} blocos, {sum(sizes) / 1e6:.2f} MB", flush=True)


def publish_metadata(region: Region, correction: dict) -> None:
    sources = [LAND_SOURCE] if region.inland else [LAND_SOURCE, SEA_SOURCE]
    attributions = [LAND_ATTRIBUTION] if region.inland else [LAND_ATTRIBUTION, SEA_ATTRIBUTION]
    metadata = {"source": " and ".join(sources), "attribution": " ".join(attributions)}
    metadata |= METADATA | {"bounds": region.bounds}
    if correction:
        metadata["source"] += "; " + correction["source"]
        metadata["attribution"] += " " + correction["attribution"]
        metadata["license"] = correction["license"]
        metadata["data_timestamp"] = correction["data_timestamp"]
    if region.known_issues:
        metadata["known_issues"] = region.known_issues
    content = json.dumps(metadata, indent=2, ensure_ascii=False) + "\n"
    write_atomically(region.output / "metadata.json", content.encode())
    print("metadata.json publicado", flush=True)


def build(region: Region) -> None:
    grid, margin = build_finest(region, compose_surface(region)), MAX_LEVEL_MARGIN
    print("Superfície composta e reamostrada", flush=True)
    correction = bare_ground(region, grid, *node_positions(region))
    with ThreadPoolExecutor(WORKERS) as pool:
        for level in range(MAX_LEVEL, MIN_LEVEL - 1, -1):
            publish_level(region, grid, level, margin, pool)
            if level > MIN_LEVEL:
                grid, margin = coarsen(grid), margin // 2 - 1
    publish_metadata(region, correction)


if __name__ == "__main__":
    build(selected_region())
