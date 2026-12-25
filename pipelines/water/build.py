# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4"]
# ///
import argparse
import json
import os
import zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")

import numpy as np
import rasterio

from paths import DATA, REGIONS_DIR
from sources import (
    LAKE, LAND, OCEAN, RIVER, TILE_CELLS, UNKNOWN, WORKERS,
    Source, classified_source, copernicus_source, region_heights, region_names, region_terrain, shoreline_path,
    shoreline_source,
)

GLOBAL_LEVELS = range(8)
GLOBAL_OUTPUT = DATA / "water"
BLOCK_PIXELS = 1024
CLASSES = {"land": LAND, "ocean": OCEAN, "lake": LAKE, "river": RIVER, "unknown": UNKNOWN}
CLASS_VALUES = np.array(list(CLASSES.values()), np.uint8)
FORMAT = {"tile_samples": TILE_CELLS + 1, "encoding": "zlib-u8", "classes": CLASSES}
GLOBAL_METADATA = {
    "source": (
        "GEBCO_2026 Type Identifier Grid (15 arc-second): land is code 0, or south of 60S any cell whose "
        "GEBCO_2026 ice surface is above 0 m; ocean is every other cell connected to the world ocean; "
        "enclosed cells are unknown because the grid does not tell lakes from dry depressions"
    ),
    "attribution": "GEBCO Compilation Group (2026) GEBCO 2026 Grid (doi: 10.5285/4f68d5c7-45eb-f999-e063-7086abc036fa)",
}
REGION_METADATA = {
    "source": "Copernicus DEM GLO-30 Water Body Mask (WBM, 1 arc-second); cells absent from the archive are ocean",
    "attribution": (
        "produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 "
        "provided under COPERNICUS by the European Union and ESA; all rights reserved. "
        "The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability "
        "for any use of the Copernicus WorldDEM-30."
    ),
}


def region_metadata(name: str) -> dict:
    path = shoreline_path(name)
    if not path.exists():
        return REGION_METADATA
    with rasterio.open(path) as dataset:
        tags = dataset.tags()
    scenes = json.loads(tags["scenes"])
    years = sorted({scene["taken"][:4] for scene in scenes})
    return {
        "source": (
            f"{REGION_METADATA['source']}; the line between land and ocean was replaced by the median waterline of "
            f"{len(scenes)} Sentinel-2 L2A dates (NDWI of bands B03 and B08 above 0.05 in at least half of the clear "
            "observations); OpenStreetMap coastline confirms detached rocks and breakwaters; rivers and lakes are "
            "unchanged"
        ),
        "attribution": (
            f"{REGION_METADATA['attribution']} Contains modified Copernicus Sentinel data {years[0]}-{years[-1]}. "
            "© OpenStreetMap contributors"
        ),
        "license": (
            "Copernicus WorldDEM-30: free licence with the attribution above; Copernicus Sentinel data: free, full and "
            "open access with attribution, https://sentinels.copernicus.eu/documents/247904/690755/Sentinel_Data_Legal_Notice; "
            "OpenStreetMap: ODbL 1.0, https://www.openstreetmap.org/copyright"
        ),
        "data_timestamp": {"sentinel_2": scenes, "openstreetmap": tags["openstreetmap"]},
    }


def overlap_weights(low: np.ndarray, high: np.ndarray, pixel_count: int) -> np.ndarray:
    pixels = np.arange(pixel_count)
    return np.clip(np.minimum(pixels + 1, high[:, None]) - np.maximum(pixels, low[:, None]), 0, None)


def most_frequent(source: Source, level: int, rows: np.ndarray, columns: np.ndarray, height: int | None) -> np.ndarray:
    spacing = source.spacing(level)
    row_edges = [rows * spacing + source.row_offset + side * spacing / 2 for side in (-1, 1)]
    column_edges = [columns * spacing + source.column_offset + side * spacing / 2 for side in (-1, 1)]
    if height is not None:
        row_edges = [np.clip(edge, 0, height) for edge in row_edges]
    top, bottom = int(np.floor(row_edges[0][0])), int(np.ceil(row_edges[1][-1]))
    left, right = int(np.floor(column_edges[0][0])), int(np.ceil(column_edges[1][-1]))
    pixels = source.read(top, bottom, left, right)
    if (pixels == pixels[0, 0]).all():
        return np.full((len(rows), len(columns)), pixels[0, 0], np.uint8)
    present = [value for value in CLASS_VALUES if (pixels == value).any()]
    row_weights = overlap_weights(row_edges[0] - top, row_edges[1] - top, pixels.shape[0])
    column_weights = overlap_weights(column_edges[0] - left, column_edges[1] - left, pixels.shape[1])
    sums = np.stack([row_weights @ (pixels == value).astype(np.float64) @ column_weights.T for value in present])
    return np.array(present, np.uint8)[sums.argmax(axis=0)]


def write_atomically(path: Path, content: bytes) -> None:
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_bytes(content)
    temporary.replace(path)


def publish_tile(output: Path, level: int, x: int, y: int, samples: np.ndarray) -> int:
    content = zlib.compress(samples.tobytes(), 9)
    write_atomically(output / str(level) / str(x) / f"{y}.bin", content)
    return len(content)


def publish_metadata(output: Path, metadata: dict) -> None:
    write_atomically(output / "metadata.json", (json.dumps(metadata, indent=2, ensure_ascii=False) + "\n").encode())
    print(f"{output}/metadata.json publicado", flush=True)


def build_global() -> None:
    source = classified_source()
    height = 180 * source.pixels_per_degree
    for level in GLOBAL_LEVELS:
        columns, rows = 2 ** (level + 1), 2**level
        for x in range(columns):
            (GLOBAL_OUTPUT / str(level) / str(x)).mkdir(parents=True, exist_ok=True)
        step = max(1, int(BLOCK_PIXELS / source.spacing(level)))

        def publish_row(y: int) -> int:
            row_nodes = np.arange(y * TILE_CELLS, (y + 1) * TILE_CELLS + 1)
            band = np.empty((len(row_nodes), columns * TILE_CELLS + 1), np.uint8)
            for first_row in range(0, band.shape[0], step):
                for first_column in range(0, band.shape[1], step):
                    column_nodes = np.arange(first_column, min(first_column + step, band.shape[1]))
                    nodes = row_nodes[first_row : first_row + step]
                    band[first_row : first_row + step, first_column : first_column + step] = most_frequent(
                        source, level, nodes, column_nodes, height
                    )
            return sum(
                publish_tile(GLOBAL_OUTPUT, level, x, y, band[:, x * TILE_CELLS : (x + 1) * TILE_CELLS + 1])
                for x in range(columns)
            )

        with ThreadPoolExecutor(WORKERS) as pool:
            size = sum(pool.map(publish_row, range(rows)))
        print(f"Global, nível {level}: {columns * rows} blocos, {size / 1e6:.2f} MB", flush=True)
    levels = {"min_level": GLOBAL_LEVELS[0], "max_level": GLOBAL_LEVELS[-1]}
    publish_metadata(GLOBAL_OUTPUT, GLOBAL_METADATA | levels | FORMAT)


def build_region(name: str, regions: Path, dry_sea_floor: bool) -> None:
    terrain, tiles = region_terrain(name)
    original, _ = copernicus_source(tiles)
    corrected = shoreline_source(name, original) if shoreline_path(name).exists() else None
    output = regions / name / "water"

    for level, group in tiles.items():

        def publish(tile: tuple[int, int]) -> int:
            x, y = tile
            row_nodes = np.arange(y * TILE_CELLS, (y + 1) * TILE_CELLS + 1)
            column_nodes = np.arange(x * TILE_CELLS, (x + 1) * TILE_CELLS + 1)
            (output / str(level) / str(x)).mkdir(parents=True, exist_ok=True)
            samples = most_frequent(original, level, row_nodes, column_nodes, None)
            if corrected:
                before, samples = samples, most_frequent(corrected, level, row_nodes, column_nodes, None)
                replaced = np.isin(before, (LAND, OCEAN)) & np.isin(samples, (LAND, OCEAN))
                if not dry_sea_floor:
                    replaced &= (samples == OCEAN) | (before == LAND) | (region_heights(name, level, x, y) >= 0)
                samples = np.where(replaced, samples, before)
            return publish_tile(output, level, x, y, samples)

        with ThreadPoolExecutor(WORKERS) as pool:
            size = sum(pool.map(publish, group))
        print(f"{name}, nível {level}: {len(group)} blocos, {size / 1e6:.2f} MB", flush=True)
    levels = {key: terrain[key] for key in ("min_level", "max_level")}
    metadata = region_metadata(name)
    if corrected:
        metadata["sand_over_sea_floor"] = "land" if dry_sea_floor else "ocean where the published terrain is below 0 m"
    publish_metadata(output, metadata | levels | FORMAT | {"bounds": terrain["bounds"]})


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera as máscaras de água globais e regionais.")
    parser.add_argument("targets", nargs="*", help="global ou nome da região; vazio gera tudo")
    parser.add_argument("--regions-output", type=Path, default=REGIONS_DIR, help="pasta onde gravar as regiões")
    parser.add_argument(
        "--dry-sea-floor", action="store_true", help="devolve à terra também a areia que o relevo publicado traz abaixo de 0 m"
    )
    options = parser.parse_args()
    targets = options.targets or ["global", *region_names()]
    with rasterio.Env(GDAL_CACHEMAX=128):
        for target in targets:
            build_global() if target == "global" else build_region(target, options.regions_output, options.dry_sea_floor)


if __name__ == "__main__":
    main()
