# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "shapely>=2.1"]
# ///
import argparse
import json
import shutil
import zlib
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from itertools import repeat
from pathlib import Path

import numpy as np
import rasterio
import shapely
from rasterio.features import rasterize
from rasterio.transform import from_bounds as transform_from_bounds
from rasterio.windows import from_bounds
from shapely import LineString, Polygon

from carriageway import carriageway_mask, clear_palms
from obstacles import obstacle_mask, water_mask
from regions import CROP_REGIONS, LEVEL, NDVI_REGIONS, REGIONS, TILE_DEGREES, output_path, source_path, tile_bounds, tile_range
from sources import CANOPY_NODATA, COVER_CROPLAND, COVER_GRASS, COVER_MANGROVE, COVER_TREE

CELLS = 256
CANOPY_SAMPLES = 2
OBSTACLE_SAMPLES = 4
BLOCK_TILES = 8
WORKERS = 3
LOWEST_TREE_M = 3
TALLEST_TREE_M = 60
GREEN_ALL_YEAR = 50
UNKNOWN_HEIGHT = 255
KINDS = {"none": 0, "tree": 1, "mangrove": 2, "grass": 3, "shrub": 4}
HEIGHT_SOURCES = {"none": 0, "canopy_1m_model": 1, "canopy_10m_model": 2, "unknown": 3}
OPENSTREETMAP_KINDS = {"wood": "tree", "scrub": "shrub", "heath": "grass", "grassland": "grass"}


def read_window(path: Path, bounds: tuple, shape: tuple[int, int], outside: int) -> np.ndarray:
    with rasterio.open(path) as source:
        window = from_bounds(*bounds, source.transform)
        return source.read(1, window=window, out_shape=shape, boundless=True, fill_value=outside)


def reduce_cells(pixels: np.ndarray, samples: int) -> np.ndarray:
    rows, columns = pixels.shape[0] // samples, pixels.shape[1] // samples
    return pixels.reshape(rows, samples, columns, samples).swapaxes(1, 2).reshape(rows, columns, samples * samples)


def classify_with_canopy(region: str, bounds: tuple, shape: tuple[int, int]) -> tuple[np.ndarray, ...]:
    fine = tuple(size * CANOPY_SAMPLES for size in shape)
    canopy = reduce_cells(read_window(source_path(region, "canopy.tif"), bounds, fine, CANOPY_NODATA), CANOPY_SAMPLES)
    cover = read_window(source_path(region, "land_cover.tif"), bounds, shape, 0)
    coarse = read_window(source_path(region, "coarse_canopy.tif"), bounds, shape, CANOPY_NODATA)
    is_known = canopy != CANOPY_NODATA
    is_canopy = is_known & (canopy >= LOWEST_TREE_M)
    count = is_canopy.sum(axis=2)
    has_canopy = count * 2 >= canopy.shape[2]
    fine_height = np.rint((canopy * is_canopy).sum(axis=2) / np.maximum(count, 1))
    is_gap = is_known.sum(axis=2) * 2 < canopy.shape[2]
    fills_gap = is_gap & np.isin(cover, (COVER_TREE, COVER_MANGROVE))
    fills_gap &= (coarse >= LOWEST_TREE_M) & (coarse != CANOPY_NODATA)
    height = np.where(fills_gap, coarse, np.where(has_canopy, fine_height, 0)).clip(0, TALLEST_TREE_M).astype(np.uint8)
    source = np.select([fills_gap, has_canopy], [HEIGHT_SOURCES["canopy_10m_model"], HEIGHT_SOURCES["canopy_1m_model"]])
    is_tree = has_canopy | fills_gap
    kind = np.select(
        [is_tree & (cover == COVER_MANGROVE), is_tree,
         (cover == COVER_GRASS) | ((cover == COVER_CROPLAND) & (region in CROP_REGIONS))],
        [KINDS["mangrove"], KINDS["tree"], KINDS["grass"]],
    )
    return kind.astype(np.uint8), height, source.astype(np.uint8)


def openstreetmap_area(item: dict) -> shapely.Geometry:
    lines = {"outer": [], "inner": []}
    for part in item.get("members", [item | {"role": "outer"}]):
        points = [(point["lon"], point["lat"]) for point in part.get("geometry", ())]
        if len(points) > 1:
            lines[part["role"] or "outer"].append(LineString(points))
    outer, inner = (
        shapely.union_all([Polygon(ring.exterior) for ring in shapely.polygonize(lines[role]).geoms])
        for role in ("outer", "inner")
    )
    return outer.difference(inner)


def classify_with_openstreetmap(region: str, bounds: tuple, shape: tuple[int, int]) -> tuple[np.ndarray, ...]:
    elements = json.loads(source_path(region, "openstreetmap.json").read_text())["elements"]
    areas = [(openstreetmap_area(item), KINDS[OPENSTREETMAP_KINDS[item["tags"]["natural"]]]) for item in elements]
    areas = sorted((area for area in areas if not area[0].is_empty), key=lambda area: -area[0].area)
    transform = transform_from_bounds(*bounds, shape[1], shape[0])
    kind = rasterize(areas, out_shape=shape, transform=transform, dtype=np.uint8)
    is_green = read_window(source_path(region, "greenness.tif"), bounds, shape, 0) >= GREEN_ALL_YEAR
    kind[~is_green & np.isin(kind, (KINDS["tree"], KINDS["shrub"]))] = KINDS["none"]
    is_tree = kind == KINDS["tree"]
    height = np.where(is_tree, UNKNOWN_HEIGHT, 0).astype(np.uint8)
    source = np.where(is_tree, HEIGHT_SOURCES["unknown"], 0).astype(np.uint8)
    return kind, height, source


def build_block(region: str, block: tuple[int, int, int, int], output: Path) -> Counter:
    x, y, columns, rows = block
    bounds, shape = tile_bounds(*block), (rows * CELLS, columns * CELLS)
    classify = classify_with_canopy if source_path(region, "canopy.tif").exists() else classify_with_openstreetmap
    planes = np.stack(classify(region, bounds, shape))
    statistics = Counter()
    if not planes[0].any():
        return statistics
    west, south, east, north = REGIONS[region]
    longitudes = bounds[0] + (np.arange(shape[1]) + 0.5) * TILE_DEGREES / CELLS
    latitudes = bounds[3] - (np.arange(shape[0]) + 0.5) * TILE_DEGREES / CELLS
    is_inside = np.outer((latitudes >= south) & (latitudes <= north), (longitudes >= west) & (longitudes <= east))
    is_wet = water_mask(region, *block, CELLS)
    obstacles = reduce_cells(obstacle_mask(region, *block, CELLS * OBSTACLE_SAMPLES), OBSTACLE_SAMPLES)
    middle = [row * OBSTACLE_SAMPLES + column for row in (1, 2) for column in (1, 2)]
    is_blocked = obstacles[:, :, middle].any(axis=2)
    is_on_road = carriageway_mask(region, *block)
    statistics["células de planta sobre a pista"] = int((is_on_road & (planes[0] > 0) & ~is_blocked & is_inside).sum())
    is_blocked |= is_on_road
    is_tree = planes[2] > 0
    statistics["células de árvore sobre água"] = int((is_tree & is_wet & is_inside).sum())
    statistics["células de árvore sobre prédio, rua ou rio"] = int((is_tree & is_blocked & ~is_wet & is_inside).sum())
    planes[:, is_wet | is_blocked | ~is_inside] = 0
    for name, value in KINDS.items():
        statistics[name] = int((planes[0] == value).sum())
    for name, value in HEIGHT_SOURCES.items():
        statistics["height:" + name] = int((planes[2] == value).sum())
    for row in range(rows):
        for column in range(columns):
            tile = planes[:, row * CELLS : (row + 1) * CELLS, column * CELLS : (column + 1) * CELLS]
            if tile[0].any():
                folder = output / str(x + column)
                folder.mkdir(exist_ok=True)
                content = zlib.compress(tile.tobytes(), 9)
                (folder / f"{y + row}.bin").write_bytes(content)
                statistics["tiles"] += 1
                statistics["bytes"] += len(content)
    return statistics


def describe(region: str) -> dict:
    if region not in NDVI_REGIONS:
        dates = json.loads(source_path(region, "canopy_dates.json").read_text())
        crops = (
            {"crops": "lavoura do ESA WorldCover (cana e outras) desenhada como capim; a espécie não vem da fonte"}
            if region in CROP_REGIONS else {}
        )
        return crops | {
            "source": (
                "Meta e WRI, Canopy Height Maps v2 (1 m): presença e altura da copa; ETH Global Canopy Height 2020 "
                "(10 m): onde o mapa de 1 m não tem dado; ESA WorldCover 2021 v200 (10 m): mangue e gramado; "
                "prédios, ruas, rios e água locais: áreas sem vegetação"
            ),
            "attribution": (
                "Meta and World Resources Institute (WRI) 2026, High Resolution Canopy Height Maps v2, "
                "source imagery © 2016 Vantor (CC BY 4.0); Lang, Jetz, Schindler e Wegner 2023, "
                "ETH Global Canopy Height 2020 (CC BY 4.0); © ESA WorldCover project 2021 / Contains modified "
                "Copernicus Sentinel data (2021) processed by ESA WorldCover consortium (CC BY 4.0); "
                "© colaboradores do OpenStreetMap (ODbL)"
            ),
            "license": "CC-BY-4.0",
            "data_timestamp": f"{dates[-1]}T00:00:00Z",
            "imagery_dates": [dates[0], dates[-1]],
            "height_origin": "model",
        }
    scenes = json.loads(source_path(region, "scenes.json").read_text())
    dates = sorted(scene.split("_")[2] for scene in scenes)
    newest = dates[-1]
    return {
        "source": (
            "OpenStreetMap: limites de mata, arbustos e campo; Sentinel-2 L2A: mediana do NDVI de "
            f"{len(scenes)} imagens da estação seca, mínimo {GREEN_ALL_YEAR / 100}; "
            "prédios, ruas, rios e água locais: áreas sem vegetação"
        ),
        "attribution": "© colaboradores do OpenStreetMap; contém dados modificados do Copernicus Sentinel (2025 e 2026)",
        "license": "ODbL-1.0",
        "data_timestamp": f"{newest[:4]}-{newest[4:6]}-{newest[6:]}T00:00:00Z",
        "height_origin": "unknown",
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera os blocos de vegetação de uma região.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    left, top, right, bottom = tile_range(region)
    blocks = [
        (x, y, min(BLOCK_TILES, right - x), min(BLOCK_TILES, bottom - y))
        for x in range(left, right, BLOCK_TILES)
        for y in range(top, bottom, BLOCK_TILES)
    ]
    output = output_path(region)
    fresh, old = output.with_name("vegetation.partial"), output.with_name("vegetation.old")
    shutil.rmtree(fresh, ignore_errors=True)
    fresh.mkdir(parents=True)
    totals = Counter()
    with ProcessPoolExecutor(WORKERS) as pool:
        for statistics in pool.map(build_block, repeat(region), blocks, repeat(fresh)):
            totals += statistics
    size, tiles = totals.pop("bytes"), totals.pop("tiles")
    metadata = describe(region) | {
        "tree_positions": "generated",
        "tree_positions_note": (
            "As fontes informam onde há copa, e a altura dela quando existe, não cada árvore. "
            "A posição e a forma de cada árvore são geradas a partir da grade."
        ),
        "level": LEVEL,
        "encoding": "zlib-u8",
        "tile_cells": CELLS,
        "planes": ["kind", "height_m", "height_source"],
        "kinds": KINDS,
        "height_sources": HEIGHT_SOURCES,
        "unknown_height": UNKNOWN_HEIGHT,
        "bounds": REGIONS[region],
        "tiles": tiles,
        "cells": {name: totals[name] for name in list(KINDS)[1:]},
        "cells_by_height_source": {name: totals["height:" + name] for name in list(HEIGHT_SOURCES)[1:]},
    }
    (fresh / "metadata.json").write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n")
    palms = output / "palms.json"
    if palms.exists():
        cleared, moved, dropped = clear_palms(region, json.loads(palms.read_text(encoding="utf-8")))
        (fresh / "palms.json").write_text(json.dumps(cleared, ensure_ascii=False) + "\n", encoding="utf-8")
        print(f"palmeiras: {moved} afastadas da pista, {dropped} sem lugar fora dela", flush=True)
    shutil.rmtree(old, ignore_errors=True)
    if output.exists():
        output.rename(old)
    fresh.rename(output)
    shutil.rmtree(old, ignore_errors=True)
    print(f"{region}: {tiles} blocos, {size / 1e6:.2f} MB, {dict(totals)}", flush=True)


if __name__ == "__main__":
    main()
