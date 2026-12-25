# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4"]
# ///
import argparse
import json
import math
import re
import warnings
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.error import HTTPError

from sources import (
    CANOPY_NODATA, CANOPY_URL, COARSE_CANOPY_URL, LAND_COVER_URL, SENTINEL_BAD_CLASSES,
    dry_season_scenes, fetch, map_tiles, overpass, quadkeys,
)
from regions import NDVI_REGIONS, REGIONS, TILE_DEGREES, source_path, tile_bounds, tile_range

import numpy as np
import rasterio
from rasterio.enums import Resampling
from rasterio.merge import merge
from rasterio.transform import from_bounds as transform_from_bounds
from rasterio.vrt import WarpedVRT
from rasterio.warp import transform_bounds
from rasterio.windows import Window, from_bounds

CANOPY_CELLS = 512
BLOCK = 2048
SCENES = 9
GREENNESS_CELLS = 128
GREENNESS_NODATA = -128
DATE = re.compile(r"\d{4}-\d{2}-\d{2}")


def write_raster(path: Path, pixels: np.ndarray, bounds: tuple, nodata: int) -> None:
    transform = transform_from_bounds(*bounds, pixels.shape[1], pixels.shape[0])
    temporary = path.with_name("partial_" + path.name)
    with rasterio.open(
        temporary, "w", driver="GTiff", height=pixels.shape[0], width=pixels.shape[1], count=1, dtype=pixels.dtype,
        crs="EPSG:4326", transform=transform, nodata=nodata, tiled=True, compress="deflate",
    ) as target:
        target.write(pixels, 1)
    temporary.replace(path)


def download_window(region: str, name: str, url: str, nodata: int) -> None:
    sources = [rasterio.open(url.format(tile=tile)) for tile in map_tiles(REGIONS[region])]
    pixels, transform = merge(sources, bounds=REGIONS[region], nodata=nodata)
    west, north = transform.c, transform.f
    bounds = west, north + transform.e * pixels.shape[1], west + transform.a * pixels.shape[2], north
    write_raster(source_path(region, name), pixels[0], bounds, nodata)
    for source in sources:
        source.close()


def download_canopy(region: str) -> None:
    left, top, right, bottom = tile_range(region)
    bounds = tile_bounds(left, top, right - left, bottom - top)
    width, height = (right - left) * CANOPY_CELLS, (bottom - top) * CANOPY_CELLS
    transform = transform_from_bounds(*bounds, width, height)
    path = source_path(region, "canopy.tif")
    temporary = path.with_name("partial_canopy.tif")
    keys = quadkeys(REGIONS[region])

    def read_key(key: str) -> dict[tuple[int, int], np.ndarray]:
        blocks = {}
        try:
            source = rasterio.open(f"{CANOPY_URL}/chm/{key}.tif", overview_level=0)
        except rasterio.errors.RasterioIOError as problem:
            if "404" not in str(problem):
                raise
            print(f"{key}: ausente no acervo", flush=True)
            return blocks
        with source, WarpedVRT(
            source, crs="EPSG:4326", transform=transform, width=width, height=height,
            resampling=Resampling.nearest, add_alpha=True,
        ) as warped:
            covered = transform_bounds(source.crs, "EPSG:4326", *source.bounds)
            area = from_bounds(*covered, transform)
            rows = range(max(0, int(area.row_off) // BLOCK), int(area.row_off + area.height) // BLOCK + 1)
            columns = range(max(0, int(area.col_off) // BLOCK), int(area.col_off + area.width) // BLOCK + 1)
            for row in rows:
                for column in columns:
                    if row * BLOCK >= height or column * BLOCK >= width:
                        continue
                    window = Window(
                        column * BLOCK, row * BLOCK,
                        min(BLOCK, width - column * BLOCK), min(BLOCK, height - row * BLOCK),
                    )
                    pixels, is_valid = warped.read((1, 2), window=window)
                    pixels[is_valid == 0] = CANOPY_NODATA
                    if (pixels != CANOPY_NODATA).any():
                        blocks[row, column] = pixels
        print(f"{key}: {len(blocks)} janelas", flush=True)
        return blocks

    with rasterio.open(
        temporary, "w", driver="GTiff", height=height, width=width, count=1, dtype="uint8", crs="EPSG:4326",
        transform=transform, nodata=CANOPY_NODATA, tiled=True, blockxsize=CANOPY_CELLS, blockysize=CANOPY_CELLS,
        compress="deflate", predictor=2, num_threads=2, bigtiff="yes", sparse_ok=True,
    ) as target:
        merged: dict[tuple[int, int], np.ndarray] = {}
        for start in range(0, len(keys), 3):
            with ThreadPoolExecutor(3) as pool:
                for blocks in pool.map(read_key, keys[start : start + 3]):
                    for position, pixels in blocks.items():
                        known = merged.get(position)
                        merged[position] = pixels if known is None else np.where(known == CANOPY_NODATA, pixels, known)
        for (row, column), pixels in sorted(merged.items()):
            window = Window(column * BLOCK, row * BLOCK, pixels.shape[1], pixels.shape[0])
            target.write(pixels, 1, window=window)
    temporary.replace(path)


def download_canopy_dates(region: str) -> None:
    dates = set()
    for key in quadkeys(REGIONS[region]):
        try:
            content = json.loads(fetch(f"{CANOPY_URL}/metadata/{key}.geojson"))
        except HTTPError as problem:
            if problem.code != 404:
                raise
            continue
        dates |= {value[:10] for item in content["features"] for value in item["properties"].values()
                  if isinstance(value, str) and DATE.match(value)}
    source_path(region, "canopy_dates.json").write_text(json.dumps(sorted(dates)))


def download_greenness(region: str) -> None:
    woods = json.loads(source_path(region, "openstreetmap.json").read_text())["elements"]
    points = [point for item in woods for part in item.get("members", [item]) for point in part.get("geometry", [])]
    longitudes, latitudes = [point["lon"] for point in points], [point["lat"] for point in points]
    left, right = (math.floor((value + 180) / TILE_DEGREES) for value in (min(longitudes), max(longitudes)))
    top, bottom = (math.floor((90 - value) / TILE_DEGREES) for value in (max(latitudes), min(latitudes)))
    columns, rows = right - left + 1, bottom - top + 1
    bounds = tile_bounds(left, top, columns, rows)
    width, height = columns * GREENNESS_CELLS, rows * GREENNESS_CELLS
    transform = transform_from_bounds(*bounds, width, height)
    center = (bounds[0] + bounds[2]) / 2, (bounds[1] + bounds[3]) / 2
    scenes = dry_season_scenes(*center)[:SCENES]

    def read_band(scene: dict, band: str) -> np.ndarray:
        with rasterio.open(scene["assets"][band]["href"]) as source, WarpedVRT(
            source, crs="EPSG:4326", transform=transform, width=width, height=height, resampling=Resampling.nearest,
        ) as warped:
            return warped.read(1).astype(np.float32)

    def read_scene(scene: dict) -> np.ndarray:
        red, infrared, classes = (read_band(scene, band) for band in ("red", "nir", "scl"))
        greenness = (infrared - red) / np.maximum(infrared + red, 1)
        greenness[np.isin(classes, SENTINEL_BAD_CLASSES)] = np.nan
        print(f"{scene['id']}: {np.isfinite(greenness).mean():.0%} sem nuvem", flush=True)
        return greenness

    with ThreadPoolExecutor(3) as pool:
        stack = np.stack(list(pool.map(read_scene, scenes)))
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", RuntimeWarning)
        median = np.nanmedian(stack, axis=0)
    pixels = np.where(np.isfinite(median), np.round(median * 100), GREENNESS_NODATA).astype(np.int8)
    write_raster(source_path(region, "greenness.tif"), pixels, bounds, GREENNESS_NODATA)
    source_path(region, "scenes.json").write_text(json.dumps([scene["id"] for scene in scenes], indent=2))


def download_openstreetmap(region: str) -> None:
    west, south, east, north = REGIONS[region]
    box = f"[bbox:{south},{west},{north},{east}]"
    query = f'[out:json][timeout:150]{box};nwr["natural"~"^(wood|scrub|heath|grassland)$"];out geom;'
    if region not in NDVI_REGIONS:
        query = f'[out:json][timeout:150]{box};node["natural"="tree"];out skel;'
    source_path(region, "openstreetmap.json").write_text(json.dumps(overpass(query)))


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa as fontes de vegetação de uma região.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--refresh", action="store_true", help="baixa de novo mesmo que o arquivo já exista")
    options = parser.parse_args()
    region = options.region
    if region not in NDVI_REGIONS:
        steps = {
            "land_cover.tif": lambda name: download_window(name, "land_cover.tif", LAND_COVER_URL, 0),
            "coarse_canopy.tif": lambda name: download_window(name, "coarse_canopy.tif", COARSE_CANOPY_URL, 255),
            "canopy_dates.json": download_canopy_dates,
            "canopy.tif": download_canopy,
            "openstreetmap.json": download_openstreetmap,
        }
    else:
        steps = {"openstreetmap.json": download_openstreetmap, "greenness.tif": download_greenness}
    for name, step in steps.items():
        path = source_path(region, name)
        path.parent.mkdir(parents=True, exist_ok=True)
        if path.exists() and not options.refresh:
            print(f"{name}: já baixado. Use --refresh para atualizar.")
            continue
        step(region)
        print(f"{region}/{name}: {path.stat().st_size / 1e6:.1f} MB", flush=True)


if __name__ == "__main__":
    main()
