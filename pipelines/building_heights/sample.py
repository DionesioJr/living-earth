# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "shapely>=2.1", "rasterio>=1.4", "pyproj>=3.7"]
# ///
import argparse
import io
import json
import math
import time
import urllib.request
from multiprocessing import Pool

import numpy
import rasterio
from rasterio import features
from rasterio.transform import from_origin
from rasterio.windows import Window
from pyproj import Transformer

from tiles import cache_folder, input_folder, read_buildings, region_argument, tile_keys, write_atomically

CLIENT = "earth-buildings-pipeline/1.0"
BUCKET = "https://storage.googleapis.com/open-buildings-temporal-data/v1/"
YEAR = "2023_06_30"
UTM_CODES = {"recife": 32725, "fernando_de_noronha": 32725}
S2_CELLS = {"recife": "07", "rio_de_janeiro": "01"}
INLAND_S2_CELL = "07"
HEIGHT_BAND, PRESENCE_BAND = 2, 3
SOURCE_PIXEL_M = 0.5
CELL_M = 2.0
FACTOR = int(CELL_M / SOURCE_PIXEL_M)
MARGIN_M = 8.0
BUILT_PRESENCE = 0.34
GDAL_OPTIONS = {
    "GDAL_DISABLE_READDIR_ON_OPEN": "EMPTY_DIR",
    "GDAL_HTTP_MAX_RETRY": "6",
    "GDAL_HTTP_RETRY_DELAY": "2",
    "GDAL_HTTP_MULTIRANGE": "YES",
    "GDAL_HTTP_MERGE_CONSECUTIVE_RANGES": "YES",
    "CPL_VSIL_CURL_CACHE_SIZE": "64000000",
    "VSI_CACHE": "TRUE",
}
OPENED = {}


def utm_code(region: str, key: tuple[int, int]) -> int:
    if region in UTM_CODES:
        return UTM_CODES[region]
    longitude = (key[0] + 0.5) * 180 / 2**14 - 180
    latitude = 90 - (key[1] + 0.5) * 180 / 2**14
    return (32700 if latitude < 0 else 32600) + int((longitude + 180) // 6) + 1


def manifest(region: str, epsg: int) -> list[tuple[float, float, float, float, str]]:
    path = cache_folder(region) / f"manifest_{epsg}.json"
    if not path.exists():
        name = f"{S2_CELLS.get(region, INLAND_S2_CELL)}_EPSG_{epsg}_{YEAR}.json"
        request = urllib.request.Request(BUCKET + "manifests/" + name, headers={"User-Agent": CLIENT})
        with urllib.request.urlopen(request, timeout=120) as response:
            write_atomically(path, response.read())
    content = json.loads(path.read_text())
    prefix = content["uriPrefix"].replace("gs://", "https://storage.googleapis.com/")
    sources = []
    for source in content["tilesets"][0]["sources"]:
        transform, size = source["affineTransform"], source["dimensions"]
        west, north = transform["translateX"], transform["translateY"]
        east, south = west + size["width"] * SOURCE_PIXEL_M, north - size["height"] * SOURCE_PIXEL_M
        sources.append((west, south, east, north, prefix + source["uris"][0]))
    return sources


def raster_of(sources: list, west: float, south: float, columns: int, rows: int) -> numpy.ndarray:
    east, north = west + columns * CELL_M, south + rows * CELL_M
    merged = numpy.full((2, rows, columns), numpy.nan, dtype=numpy.float32)
    for left, bottom, right, top, url in sources:
        if not (left < east and west < right and bottom < north and south < top):
            continue
        if not numpy.isnan(merged[0]).any():
            break
        first_column = max(0, round((left - west) / CELL_M))
        last_column = min(columns, round((right - west) / CELL_M))
        first_row = max(0, round((north - top) / CELL_M))
        last_row = min(rows, round((north - bottom) / CELL_M))
        if first_column >= last_column or first_row >= last_row:
            continue
        window = Window(
            (west + first_column * CELL_M - left) / SOURCE_PIXEL_M,
            (top - (north - first_row * CELL_M)) / SOURCE_PIXEL_M,
            (last_column - first_column) * FACTOR,
            (last_row - first_row) * FACTOR,
        )
        if url not in OPENED:
            OPENED[url] = rasterio.open(url)
        read = OPENED[url].read(
            [HEIGHT_BAND, PRESENCE_BAND],
            window=window,
            out_shape=(2, last_row - first_row, last_column - first_column),
        )
        target = merged[:, first_row:last_row, first_column:last_column]
        empty = numpy.isnan(target) & (read != OPENED[url].nodata)
        target[empty] = read[empty]
    return merged


def projected(buildings: list[dict], transformer: Transformer) -> list[list[numpy.ndarray]]:
    rings = [numpy.asarray(ring) for building in buildings for ring in building["rings"]]
    joined = numpy.concatenate(rings)
    x, y = transformer.transform(joined[:, 0], joined[:, 1])
    pieces = numpy.split(numpy.column_stack((x, y)), numpy.cumsum([len(ring) for ring in rings])[:-1])
    found, start = [], 0
    for building in buildings:
        found.append(pieces[start : start + len(building["rings"])])
        start += len(building["rings"])
    return found


def statistics(region: str, key: tuple[int, int], sources: list) -> numpy.ndarray:
    buildings = read_buildings(input_folder(region), key)
    transformer = Transformer.from_crs(4326, utm_code(region, key), always_xy=True)
    shapes = projected(buildings, transformer)
    every = numpy.concatenate([rings[0] for rings in shapes])
    west = math.floor((every[:, 0].min() - MARGIN_M) / CELL_M) * CELL_M
    south = math.floor((every[:, 1].min() - MARGIN_M) / CELL_M) * CELL_M
    columns = math.ceil((every[:, 0].max() + MARGIN_M - west) / CELL_M)
    rows = math.ceil((every[:, 1].max() + MARGIN_M - south) / CELL_M)
    heights, presence = raster_of(sources, west, south, columns, rows)
    north = south + rows * CELL_M
    labels = features.rasterize(
        (({"type": "Polygon", "coordinates": rings}, index + 1) for index, rings in enumerate(shapes)),
        out_shape=(rows, columns),
        transform=from_origin(west, north, CELL_M, CELL_M),
        dtype=numpy.int32,
    )
    inside = labels > 0
    owner = labels[inside] - 1
    height = numpy.nan_to_num(heights[inside])
    built = numpy.nan_to_num(presence[inside])
    order = numpy.argsort(owner, kind="stable")
    owner, height, built = owner[order], height[order], built[order]
    starts = numpy.searchsorted(owner, numpy.arange(len(buildings) + 1))
    table = numpy.zeros((len(buildings), 4), dtype=numpy.float32)
    for index, rings in enumerate(shapes):
        first, last = starts[index], starts[index + 1]
        own_height, own_built = height[first:last], built[first:last]
        if first == last:
            x, y = rings[0].mean(axis=0)
            column, row = int((x - west) // CELL_M), int((north - y) // CELL_M)
            own_height = numpy.nan_to_num(heights[row : row + 1, column : column + 1]).ravel()
            own_built = numpy.nan_to_num(presence[row : row + 1, column : column + 1]).ravel()
        if not own_height.size:
            continue
        solid = own_height[(own_built >= BUILT_PRESENCE) & (own_height > 0)]
        if solid.size:
            table[index, :3] = (*numpy.percentile(solid, (50, 85)), solid.size / own_height.size)
        table[index, 3] = own_built.max()
    return table


def sample(job: tuple[str, tuple[int, int], list, float]) -> str:
    region, key, sources, deadline = job
    if time.monotonic() > deadline:
        return "later"
    try:
        with rasterio.Env(**GDAL_OPTIONS):
            table = statistics(region, key, sources)
    except (rasterio.errors.RasterioError, OSError) as error:
        OPENED.clear()
        return f"{key}: {error}"
    buffer = io.BytesIO()
    numpy.save(buffer, table)
    write_atomically(cache_folder(region) / f"{key[0]}_{key[1]}.npy", buffer.getvalue())
    return "done"


def main() -> None:
    parser = argparse.ArgumentParser(description="Lê a altura estimada por satélite de cada prédio.")
    region_argument(parser)
    parser.add_argument("--seconds", type=float, default=540.0)
    parser.add_argument("--box", type=float, nargs=4)
    options = parser.parse_args()
    keys = [key for key in tile_keys(options.region) if not (cache_folder(options.region) / f"{key[0]}_{key[1]}.npy").exists()]
    if options.box:
        west, south, east, north = options.box
        degrees = 180 / 2**14
        keys = [(x, y) for x, y in keys if west <= x * degrees - 180 <= east and south <= 90 - y * degrees <= north]
    deadline = time.monotonic() + options.seconds
    codes = {key: utm_code(options.region, key) for key in keys}
    sources = {code: manifest(options.region, code) for code in set(codes.values())}
    jobs = [(options.region, key, sources[codes[key]], deadline) for key in keys]
    counts = {"done": 0, "later": 0, "failed": 0}
    with Pool(min(options.workers, 8)) as pool:
        for result in pool.imap_unordered(sample, jobs, chunksize=4):
            if result in counts:
                counts[result] += 1
            else:
                counts["failed"] += 1
                print(result, flush=True)
    print(f"{options.region}: {counts}, faltavam {len(keys)} blocos", flush=True)


if __name__ == "__main__":
    main()
