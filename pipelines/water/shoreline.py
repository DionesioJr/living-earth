# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "scipy>=1.14"]
# ///
import argparse
import json
import os
import statistics
import time
import urllib.error
import urllib.parse
import urllib.request
import zlib
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")

import numpy as np
import rasterio
from rasterio.enums import Resampling
from rasterio.features import rasterize
from rasterio.transform import Affine, from_origin
from rasterio.vrt import WarpedVRT
from scipy import ndimage

from paths import DATA, WORK
from sources import (
    LAKE, LAND, OCEAN, RIVER, SHORELINE_REFINEMENT, SHORELINE_UNCHANGED, TILE_CELLS, WBM_PIXELS, WORKERS,
    copernicus_source, region_terrain, shoreline_path,
)

SCENES_URL = "https://sentinel-cogs.s3.us-west-2.amazonaws.com/sentinel-s2-l2a-cogs"
CATALOG_URL = "https://earth-search.aws.element84.com/v1/collections/sentinel-2-l2a/items"
OVERPASS_URL = "https://overpass-api.de/api/interpreter"
CLIENT = "earth-water-pipeline/1.0"
CAPITALS = json.loads((Path(__file__).resolve().parents[1] / "capitals.json").read_text())
SEARCH_URL = "https://earth-search.aws.element84.com/v1/search"
SEARCH_PERIOD = "2024-08-01T00:00:00Z/2026-12-20T00:00:00Z"
CLEAREST_CLOUD_PERCENT = 20
SCENE_DATES = 10
RAREST_REQUIRED_TILE = 0.25
OVERPASS_ATTEMPTS = 4
BUSY_STATUSES = (429, 502, 503, 504)
PIXELS_PER_DEGREE = WBM_PIXELS * SHORELINE_REFINEMENT
PIXEL_METRES = 111_320 / PIXELS_PER_DEGREE
CHUNK_ROWS = 512
SEARCH_PIXELS = round(600 / PIXEL_METRES)
RIVER_GUARD_PIXELS = round(100 / PIXEL_METRES)
READ_ATTEMPTS = 5
RETRY_SECONDS = 10
CLOUD_CLASSES = (3, 8, 9, 10)
SMALLEST_CLOUD_PIXELS = 21
WATER_INDEX_THRESHOLD = 0.05
FEWEST_OBSERVATIONS = 4
SMALLEST_REFERENCE_PIXELS = round(5_000 / PIXEL_METRES**2)
MOUTH_PIXELS = round(300 / PIXEL_METRES)
REGIONS = {
    "recife": {
        "bounds": (-35.3, -8.6, -34.7, -7.5),
        "scenes": [
            ("S2B_25MBM_20240829_0_L2A", "S2B_25LBL_20240829_0_L2A"),
            ("S2A_25MBM_20250324_0_L2A", "S2A_25LBL_20250324_0_L2A"),
            ("S2B_25MBM_20250426_0_L2A", "S2B_25LBL_20250426_0_L2A"),
            ("S2C_25MBM_20251107_0_L2A", "S2C_25LBL_20251107_0_L2A"),
            ("S2B_25MBM_20251112_0_L2A", "S2B_25LBL_20251112_0_L2A"),
            ("S2B_25MBM_20260411_0_L2A", "S2B_25LBL_20260411_0_L2A"),
            ("S2A_25MBM_20260707_0_L2A", "S2A_25LBL_20260707_0_L2A"),
            ("S2C_25MBM_20260913_0_L2A", "S2C_25LBL_20260913_0_L2A"),
            ("S2C_25MBM_20261013_0_L2A", "S2C_25LBL_20261013_0_L2A"),
            ("S2C_25MBM_20261122_0_L2A", "S2C_25LBL_20261122_0_L2A"),
        ],
        "reference": ("S2B_25MBM_20250416_0_L2A", "S2B_25LBL_20250416_0_L2A"),
    },
    "fernando_de_noronha": {
        "bounds": (-32.5, -3.9, -32.36, -3.79),
        "scenes": [
            ("S2B_25MER_20240816_0_L2A",),
            ("S2B_25MER_20240905_0_L2A",),
            ("S2B_25MER_20241015_0_L2A",),
            ("S2A_25MER_20241030_0_L2A",),
            ("S2C_25MER_20250319_0_L2A",),
            ("S2B_25MER_20250712_0_L2A",),
            ("S2B_25MER_20251129_0_L2A",),
            ("S2C_25MER_20251214_0_L2A",),
            ("S2C_25MER_20260910_0_L2A",),
            ("S2B_25MER_20261104_0_L2A",),
        ],
        "reference": ("S2B_25MER_20261124_0_L2A",),
    },
}


REGIONS |= {name: {"bounds": tuple(capital["bounds"])} for name, capital in CAPITALS.items()}


def search_scenes(bounds: tuple[float, float, float, float]) -> list[dict]:
    body = {
        "collections": ["sentinel-2-l2a"],
        "bbox": list(bounds),
        "datetime": SEARCH_PERIOD,
        "query": {"eo:cloud_cover": {"lt": CLEAREST_CLOUD_PERCENT}},
        "limit": 200,
    }
    found = []
    while body:
        request = urllib.request.Request(
            SEARCH_URL, json.dumps(body).encode(), {"User-Agent": CLIENT, "Content-Type": "application/json"}
        )
        with urllib.request.urlopen(request, timeout=90) as response:
            page = json.load(response)
        found += page["features"]
        body = next((link["body"] for link in page["links"] if link["rel"] == "next" and page["features"]), None)
    return [item for item in found if item["properties"].get("earthsearch:boa_offset_applied")]


def choose_scenes(name: str, folder: Path) -> None:
    path = folder / "scenes.json"
    if not path.exists():
        dates = {}
        for item in search_scenes(REGIONS[name]["bounds"]):
            _, tile, date, _, _ = item["id"].split("_")
            dates.setdefault(date, {})[tile] = item
        counts = Counter(tile for tiles in dates.values() for tile in tiles)
        required = {tile for tile, count in counts.items() if count >= max(counts.values()) * RAREST_REQUIRED_TILE}
        complete = [tiles for tiles in dates.values() if required <= tiles.keys()]
        clearest = sorted(complete, key=lambda tiles: statistics.mean(item["properties"]["eo:cloud_cover"] for item in tiles.values()))
        chosen = [tuple(sorted(item["id"] for item in tiles.values())) for tiles in clearest[: SCENE_DATES + 1]]
        if len(chosen) <= FEWEST_OBSERVATIONS:
            raise SystemExit(f"{name}: só {len(chosen)} datas com pouca nuvem.")
        path.write_text(json.dumps({"scenes": sorted(chosen[1:]), "reference": chosen[0]}, indent=2))
    stored = json.loads(path.read_text())
    REGIONS[name]["scenes"] = [tuple(scenes) for scenes in stored["scenes"]]
    REGIONS[name]["reference"] = tuple(stored["reference"])


def grid(name: str) -> tuple[Affine, tuple[int, int]]:
    west, south, east, north = REGIONS[name]["bounds"]
    half_pixel = 0.5 / WBM_PIXELS
    transform = from_origin(west - half_pixel, north + half_pixel, 1 / PIXELS_PER_DEGREE, 1 / PIXELS_PER_DEGREE)
    return transform, (round((north - south) * PIXELS_PER_DEGREE), round((east - west) * PIXELS_PER_DEGREE))


def original_classes(name: str) -> np.ndarray:
    west, _, _, north = REGIONS[name]["bounds"]
    _, (rows, columns) = grid(name)
    source, _ = copernicus_source(region_terrain(name)[1])
    top = round((90 - north) * WBM_PIXELS + source.row_offset - 0.5)
    left = round((west + 180) * WBM_PIXELS + source.column_offset - 0.5)
    pixels = source.read(top, top + rows // SHORELINE_REFINEMENT, left, left + columns // SHORELINE_REFINEMENT)
    return pixels.repeat(SHORELINE_REFINEMENT, axis=0).repeat(SHORELINE_REFINEMENT, axis=1)


def near(mask: np.ndarray, pixels: int) -> np.ndarray:
    return ndimage.maximum_filter(mask, size=2 * pixels + 1)


def search_area(classes: np.ndarray) -> np.ndarray:
    return near(classes == OCEAN, SEARCH_PIXELS) & near(classes == LAND, SEARCH_PIXELS)


def fetch_openstreetmap(name: str, folder: Path) -> dict:
    path = folder / "openstreetmap.json"
    if not path.exists():
        west, south, east, north = REGIONS[name]["bounds"]
        query = (
            f"[out:json][timeout:60][bbox:{south},{west},{north},{east}];"
            '(way["natural"="coastline"];way["natural"="beach"];);out geom;'
        )
        request = urllib.request.Request(
            OVERPASS_URL, urllib.parse.urlencode({"data": query}).encode(), {"User-Agent": CLIENT}
        )
        for attempt in range(1, OVERPASS_ATTEMPTS + 1):
            try:
                with urllib.request.urlopen(request, timeout=90) as response:
                    content = response.read()
                break
            except urllib.error.HTTPError as error:
                if error.code not in BUSY_STATUSES or attempt == OVERPASS_ATTEMPTS:
                    raise
                time.sleep(max(int(error.headers.get("Retry-After") or 0), 30 * attempt))
        if "remark" in json.loads(content):
            raise SystemExit("Resposta incompleta do Overpass.")
        path.write_bytes(content)
    return json.loads(path.read_text())


def scene_url(scene: str) -> str:
    _, tile, date, _, _ = scene.split("_")
    return f"{SCENES_URL}/{int(tile[:2])}/{tile[2]}/{tile[3:]}/{date[:4]}/{int(date[4:6])}/{scene}"


def scene_properties(scene: str) -> dict:
    with urllib.request.urlopen(f"{CATALOG_URL}/{scene}", timeout=60) as response:
        properties = json.load(response)["properties"]
    if not properties["earthsearch:boa_offset_applied"]:
        raise SystemExit(f"{scene}: refletância sem a correção de deslocamento.")
    return properties


def read_with_retries(dataset: WarpedVRT, window: rasterio.windows.Window) -> np.ndarray:
    for attempt in range(READ_ATTEMPTS):
        try:
            return dataset.read(1, window=window)
        except rasterio.errors.RasterioIOError:
            if attempt == READ_ATTEMPTS - 1:
                raise
            time.sleep(RETRY_SECONDS)


def read_scene(scene: str, transform: Affine, area: np.ndarray, seen: np.ndarray, water: np.ndarray) -> None:
    rows, columns = area.shape
    options = {"crs": "EPSG:4326", "transform": transform, "width": columns, "height": rows}
    layers = {"B03": Resampling.bilinear, "B08": Resampling.bilinear, "SCL": Resampling.nearest}
    datasets = {band: rasterio.open(f"{scene_url(scene)}/{band}.tif") for band in layers}
    warped = {band: WarpedVRT(datasets[band], resampling=method, **options) for band, method in layers.items()}
    for top in range(0, rows, CHUNK_ROWS):
        part = area[top : top + CHUNK_ROWS]
        used = np.flatnonzero(part.any(axis=0))
        if not len(used):
            continue
        rectangle = slice(top, top + part.shape[0]), slice(used[0], used[-1] + 1)
        window = rasterio.windows.Window.from_slices(*rectangle)
        green, infrared, scene_classes = (read_with_retries(warped[band], window) for band in layers)
        cloud = ndimage.binary_opening(
            np.isin(scene_classes, CLOUD_CLASSES), np.ones((SMALLEST_CLOUD_PIXELS, SMALLEST_CLOUD_PIXELS), bool)
        )
        green, infrared = green.astype(np.float32), infrared.astype(np.float32)
        fresh = (green > 0) & ~cloud & area[rectangle] & ~seen[rectangle]
        index = (green - infrared) / (green + infrared + 1)
        water[rectangle] |= fresh & (index > WATER_INDEX_THRESHOLD)
        seen[rectangle] |= fresh


def observe(name: str, scenes: tuple[str, ...], area: np.ndarray, folder: Path) -> tuple[np.ndarray, np.ndarray, str]:
    path = folder / f"{scenes[0]}.npz"
    if not path.exists():
        started = time.monotonic()
        transform, shape = grid(name)
        seen, water = np.zeros(shape, bool), np.zeros(shape, bool)
        taken = [scene_properties(scene)["datetime"] for scene in scenes]
        for scene in scenes:
            read_scene(scene, transform, area, seen, water)
        temporary = path.with_name("partial_" + path.name)
        np.savez_compressed(temporary, seen=np.packbits(seen), water=np.packbits(water), taken=min(taken))
        temporary.replace(path)
        print(f"{scenes[0]}: {seen.sum() / area.sum():.0%} da faixa vista, {time.monotonic() - started:.0f} s", flush=True)
    stored = np.load(path)
    seen, water = (np.unpackbits(stored[key], count=area.size).reshape(area.shape).astype(bool) for key in ("seen", "water"))
    return seen, water, str(stored["taken"])


def observe_all(name: str, area: np.ndarray, folder: Path) -> tuple[np.ndarray, np.ndarray, list[str]]:
    seen_count, water_count, taken = np.zeros(area.shape, np.uint8), np.zeros(area.shape, np.uint8), []
    with ThreadPoolExecutor(WORKERS) as pool:
        for seen, water, moment in pool.map(lambda scenes: observe(name, scenes, area, folder), REGIONS[name]["scenes"]):
            seen_count += seen
            water_count += water
            taken.append(moment)
    return seen_count, water_count, taken


def coastline_pixels(name: str, openstreetmap: dict) -> np.ndarray:
    transform, shape = grid(name)
    lines = [
        {"type": "LineString", "coordinates": [(point["lon"], point["lat"]) for point in way["geometry"]]}
        for way in openstreetmap["elements"]
        if way["tags"]["natural"] == "coastline"
    ]
    return rasterize(lines, shape, transform=transform, all_touched=True, dtype=np.uint8).astype(bool)


def touching(candidates: np.ndarray, anchors: np.ndarray) -> np.ndarray:
    labels, count = ndimage.label(candidates)
    kept = np.zeros(count + 1, bool)
    kept[np.unique(labels[anchors & candidates])] = True
    kept[0] = False
    return kept[labels]


def correct(classes: np.ndarray, seen: np.ndarray, water: np.ndarray, coastline: np.ndarray) -> np.ndarray:
    land, ocean = classes == LAND, classes == OCEAN
    known = seen >= FEWEST_OBSERVATIONS
    seen_water = known & (2 * water.astype(np.uint16) >= seen)
    seen_land = known & ~seen_water
    inland = near((classes == RIVER) | (classes == LAKE), RIVER_GUARD_PIXELS)
    is_water = (ocean & ~seen_land) | (land & seen_water & ~inland)
    new_water = touching(is_water, ocean & ~seen_land) & land
    still_land = land & ~new_water
    new_land = touching(still_land | (ocean & seen_land), still_land | coastline) & ocean
    corrected = np.full(classes.shape, SHORELINE_UNCHANGED, np.uint8)
    corrected[new_water] = OCEAN
    corrected[new_land] = LAND
    return corrected


def prepare(name: str, work: Path) -> None:
    folder = work / name
    folder.mkdir(parents=True, exist_ok=True)
    openstreetmap = fetch_openstreetmap(name, folder)
    classes = original_classes(name)
    area = search_area(classes)
    seen, water, taken = observe_all(name, area, folder)
    corrected = correct(classes, seen, water, coastline_pixels(name, openstreetmap))
    transform, (rows, columns) = grid(name)
    path = shoreline_path(name)
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name("partial_" + path.name)
    profile = {
        "driver": "GTiff", "height": rows, "width": columns, "count": 1, "dtype": "uint8", "crs": "EPSG:4326",
        "transform": transform, "nodata": SHORELINE_UNCHANGED, "tiled": True, "compress": "deflate", "zlevel": 9,
    }
    with rasterio.open(temporary, "w", **profile) as dataset:
        dataset.write(corrected, 1)
        dataset.update_tags(
            scenes=json.dumps([{"scenes": scenes, "taken": moment} for scenes, moment in zip(REGIONS[name]["scenes"], taken)]),
            openstreetmap=openstreetmap["osm3s"]["timestamp_osm_base"],
        )
    temporary.replace(path)
    hectare = PIXEL_METRES**2 / 10_000
    print(
        f"{name}: {area.sum() * hectare:.0f} ha examinados, {(corrected == LAND).sum() * hectare:.1f} ha de mar viraram terra, "
        f"{(corrected == OCEAN).sum() * hectare:.1f} ha de terra viraram mar, observações por pixel "
        f"{np.percentile(seen[area], [5, 50, 95]).astype(int).tolist()} (percentis 5, 50 e 95)",
        flush=True,
    )


def published_classes(name: str, regions: Path) -> np.ndarray:
    transform, (rows, columns) = grid(name)
    level = max(region_terrain(name)[1])
    nodes = TILE_CELLS * 2**level / 180
    node_columns = np.rint((transform.c + (np.arange(columns) + 0.5) / PIXELS_PER_DEGREE + 180) * nodes).astype(int)
    node_rows = np.rint((90 - transform.f + (np.arange(rows) + 0.5) / PIXELS_PER_DEGREE) * nodes).astype(int)
    first_x, first_y = node_columns[0] // TILE_CELLS, node_rows[0] // TILE_CELLS
    tile_rows = []
    for y in range(first_y, node_rows[-1] // TILE_CELLS + 1):
        tiles = []
        for x in range(first_x, node_columns[-1] // TILE_CELLS + 1):
            path = regions / name / "water" / str(level) / str(x) / f"{y}.bin"
            samples = np.frombuffer(zlib.decompress(path.read_bytes()), np.uint8) if path.exists() else np.full((TILE_CELLS + 1) ** 2, OCEAN, np.uint8)
            tiles.append(samples.reshape(TILE_CELLS + 1, TILE_CELLS + 1)[:-1, :-1])
        tile_rows.append(np.concatenate(tiles, axis=1))
    mosaic = np.concatenate(tile_rows)
    return mosaic[np.ix_(node_rows - first_y * TILE_CELLS, node_columns - first_x * TILE_CELLS)]


def without_specks(mask: np.ndarray) -> np.ndarray:
    labels, _ = ndimage.label(mask)
    large = np.bincount(labels.ravel()) >= SMALLEST_REFERENCE_PIXELS
    large[0] = False
    return large[labels]


def compare(name: str, work: Path, folders: list[Path]) -> None:
    original = original_classes(name)
    seen, water, taken = observe(name, REGIONS[name]["reference"], search_area(original), work / name)
    seen_land = touching(without_specks(seen & ~water), original == LAND)
    sea = touching(without_specks(seen & ~seen_land), original == OCEAN)
    shore = sea & ndimage.binary_dilation(seen & ~sea) & ~near(original == RIVER, MOUTH_PIXELS)
    print(f"{name}: referência de {taken}, fora do cálculo da máscara, {shore.sum()} pixels de margem", flush=True)
    for folder in folders:
        land = published_classes(name, folder) != OCEAN
        landward = ndimage.distance_transform_edt(~land)[shore] - 1
        seaward = ndimage.distance_transform_edt(land)[shore]
        signed = np.where(land[shore], seaward, -landward) * PIXEL_METRES
        distance = np.abs(signed)
        print(
            f"  {folder}: distância mediana {np.median(distance):.0f} m, percentil 90 {np.percentile(distance, 90):.0f} m, "
            f"pior {distance.max():.0f} m, com sinal (negativo é mar sobre a areia) mediana {np.median(signed):.0f} m, "
            f"percentis 10 e 90 {np.percentile(signed, 10):.0f} e {np.percentile(signed, 90):.0f} m",
            flush=True,
        )


def main() -> None:
    parser = argparse.ArgumentParser(description="Corrige a linha de costa das máscaras regionais com Sentinel-2.")
    parser.add_argument("regions", nargs="*", default=list(REGIONS))
    parser.add_argument("--work", type=Path, default=WORK / "shoreline")
    parser.add_argument("--compare", type=Path, nargs="+", help="mede as pastas de regiões contra a cena de referência")
    options = parser.parse_args()
    settings = {"GDAL_DISABLE_READDIR_ON_OPEN": "EMPTY_DIR", "GDAL_CACHEMAX": 256, "GDAL_HTTP_MAX_RETRY": 4, "GDAL_HTTP_TIMEOUT": 180}
    with rasterio.Env(**settings):
        for name in options.regions:
            if "scenes" not in REGIONS[name]:
                (options.work / name).mkdir(parents=True, exist_ok=True)
                choose_scenes(name, options.work / name)
            compare(name, options.work, options.compare) if options.compare else prepare(name, options.work)


if __name__ == "__main__":
    main()
