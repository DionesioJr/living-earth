# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "pillow>=11", "pyarrow>=18", "scipy>=1.14"]
# ///
import argparse
import json
import math
import multiprocessing
import os
import re
import shutil
import threading
from collections import Counter
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor, as_completed
from pathlib import Path

os.environ |= {
    "AWS_NO_SIGN_REQUEST": "YES", "AWS_REGION": "eu-central-1", "GDAL_DISABLE_READDIR_ON_OPEN": "EMPTY_DIR",
    "GDAL_HTTP_MAX_RETRY": "6", "GDAL_HTTP_RETRY_DELAY": "3", "CPL_VSIL_CURL_CACHE_SIZE": "4000000",
}

import numpy as np
import pyarrow.fs as fs
import rasterio
from PIL import Image
from rasterio.errors import RasterioIOError
from scipy.ndimage import map_coordinates

ROOT = "esa-worldcover-s2/rgbnir/2021"
FINEST = 8
BLOCK = 5
PIXELS = 512
DEGREE_PIXELS = 750
OVERVIEW = 3
FULL_REFLECTANCE = 5_000.0
QUALITY = 82
KEPT = Path.home() / ".cache/earth-world-color"
MOST_KEPT = 800
DOWNLOADS = 10
SMALLEST_FREE_BYTES = 6_000_000_000
NAME = re.compile(r"_([NS])(\d+)([EW])(\d+)_S2RGBNIR\.tif$")


def scenes() -> dict[tuple[int, int], str]:
    storage = fs.S3FileSystem(anonymous=True, region="eu-central-1")
    found = {}
    for entry in storage.get_file_info(fs.FileSelector(ROOT, recursive=True)):
        match = NAME.search(entry.path)
        if match:
            south, west = int(match[2]), int(match[4])
            found[-south if match[1] == "S" else south, -west if match[3] == "W" else west] = entry.path
    return found


def kept_path(path: str) -> Path:
    return KEPT / (Path(path).stem + ".npy")


def read_scene(path: str) -> np.ndarray:
    kept = kept_path(path)
    try:
        return np.load(kept)
    except (OSError, ValueError, EOFError):
        pixels = download(path)
    KEPT.mkdir(parents=True, exist_ok=True)
    if len(os.listdir(KEPT)) >= MOST_KEPT:
        return pixels
    temporary = kept.with_suffix(f".{os.getpid()}.{threading.get_ident()}.new")
    with temporary.open("wb") as target:
        np.save(target, pixels)
    temporary.replace(kept)
    return pixels


def download(path: str) -> np.ndarray:
    for attempt in range(4):
        try:
            with rasterio.open(f"s3://{path}", OVERVIEW_LEVEL=OVERVIEW) as source:
                return source.read([1, 2, 3])
        except RasterioIOError:
            if attempt == 3:
                raise


def filled(color: np.ndarray, valid: np.ndarray) -> np.ndarray:
    if valid.all():
        return color
    side = color.shape[0]
    if side == 1:
        return color
    weight = valid.astype(np.float32)
    half = side // 2
    total = weight.reshape(half, 2, half, 2).sum((1, 3))
    coarse = (color * weight[..., None]).reshape(half, 2, half, 2, 3).sum((1, 3)) / np.maximum(total, 1.0)[..., None]
    coarse = filled(coarse, total > 0)
    wide = coarse.repeat(2, 0).repeat(2, 1)
    return np.where(valid[..., None], color, wide)


def encoded(linear: np.ndarray) -> np.ndarray:
    linear = np.clip(linear, 0.0, 1.0)
    curve = np.where(linear <= 0.0031308, linear * 12.92, 1.055 * linear ** (1 / 2.4) - 0.055)
    return np.uint8(np.round(curve * 255))


def decoded(image: np.ndarray) -> np.ndarray:
    value = image.astype(np.float32) / 255
    return np.where(value <= 0.04045, value / 12.92, ((value + 0.055) / 1.055) ** 2.4)


def write_tile(output: Path, level: int, x: int, y: int, linear: np.ndarray) -> None:
    path = output / str(level) / str(x) / f"{y}.jpg"
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(".new")
    Image.fromarray(encoded(linear)).save(temporary, "JPEG", quality=QUALITY, optimize=True)
    temporary.replace(path)


def scenes_of(x: int, y: int, found: dict[tuple[int, int], str]) -> dict[tuple[int, int], str]:
    size = 180 / (1 << BLOCK)
    west, north = x * size - 180, 90 - y * size
    left, top = math.floor(west), math.ceil(north)
    across, down = math.ceil(west + size) - left, top - math.floor(north - size)
    wanted = {}
    for (south, tile_west), path in found.items():
        column = (tile_west - left) % 360
        row = top - south - 1
        if column < across and 0 <= row < down:
            wanted[row, column] = path
    return wanted


def build_block(output: Path, x: int, y: int, found: dict[tuple[int, int], str]) -> int:
    wanted = scenes_of(x, y, found)
    if not wanted:
        return 0
    size = 180 / (1 << BLOCK)
    west, north = x * size - 180, 90 - y * size
    left, top = math.floor(west), math.ceil(north)
    across, down = math.ceil(west + size) - left, top - math.floor(north - size)
    mosaic = np.zeros((down * DEGREE_PIXELS, across * DEGREE_PIXELS, 3), np.uint16)
    with ThreadPoolExecutor(DOWNLOADS) as pool:
        for (row, column), pixels in zip(wanted, pool.map(read_scene, wanted.values())):
            at = np.s_[row * DEGREE_PIXELS:(row + 1) * DEGREE_PIXELS, column * DEGREE_PIXELS:(column + 1) * DEGREE_PIXELS]
            mosaic[at] = pixels.transpose(1, 2, 0)
    side = PIXELS << (FINEST - BLOCK)
    steps = (np.arange(side) + 0.5) * size / side
    rows = (top - north + steps) * DEGREE_PIXELS - 0.5
    columns = (west - left + steps) * DEGREE_PIXELS - 0.5
    rows = np.clip(rows, 0, mosaic.shape[0] - 1)
    columns = np.clip(columns, 0, mosaic.shape[1] - 1)
    near = np.ix_(np.round(rows).astype(int), np.round(columns).astype(int))
    valid = mosaic[near].any(axis=2)
    if not valid.any():
        return 0
    grid = np.meshgrid(rows.astype(np.float32), columns.astype(np.float32), indexing="ij")
    color = np.stack([
        map_coordinates(mosaic[..., band].astype(np.float32), grid, order=1, mode="nearest") for band in range(3)
    ], axis=2) / FULL_REFLECTANCE
    del mosaic, grid
    color = filled(color, valid)
    written = 0
    for down in range(side // PIXELS):
        for across in range(side // PIXELS):
            part = np.s_[down * PIXELS:(down + 1) * PIXELS, across * PIXELS:(across + 1) * PIXELS]
            if valid[part].any():
                shift = FINEST - BLOCK
                write_tile(output, FINEST, (x << shift) + across, (y << shift) + down, color[part])
                written += 1
    return written


def build_parent(output: Path, level: int, x: int, y: int) -> None:
    color = np.zeros((PIXELS * 2, PIXELS * 2, 3), np.float32)
    valid = np.zeros((PIXELS * 2, PIXELS * 2), bool)
    for down in range(2):
        for across in range(2):
            path = output / str(level + 1) / str(2 * x + across) / f"{2 * y + down}.jpg"
            if path.exists():
                part = np.s_[down * PIXELS:(down + 1) * PIXELS, across * PIXELS:(across + 1) * PIXELS]
                color[part] = decoded(np.asarray(Image.open(path)))
                valid[part] = True
    color = filled(color, valid)
    write_tile(output, level, x, y, color.reshape(PIXELS, 2, PIXELS, 2, 3).mean((1, 3)))


def build_parents(output: Path, workers: int) -> None:
    for level in range(FINEST - 1, -1, -1):
        children = [(int(path.parent.name) // 2, int(path.stem) // 2) for path in (output / str(level + 1)).glob("*/*.jpg")]
        with ProcessPoolExecutor(workers, mp_context=multiprocessing.get_context("spawn")) as pool:
            jobs = [pool.submit(build_parent, output, level, *place) for place in sorted(set(children))]
            for job in as_completed(jobs):
                job.result()
        print("level", level, len(jobs), flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera a cor do chão do planeta a partir da composição Sentinel-2 aberta.")
    parser.add_argument("output", type=Path)
    parser.add_argument("--workers", type=int, default=3)
    parser.add_argument("--around", type=float, nargs=2, action="append", metavar=("LATITUDE", "LONGITUDE"))
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    found = scenes()
    size = 180 / (1 << BLOCK)
    blocks = {(math.floor((west + 180 + edge) / size) % (2 << BLOCK), math.floor((90 - south - part) / size))
              for south, west in found for edge in (0, 0.999) for part in (0.001, 1)}
    if options.around:
        blocks &= {(int((east + 180) / size), int((90 - north) / size)) for north, east in options.around}
    record = options.output / "done.txt"
    done = set(record.read_text().split()) if record.exists() else set()
    todo = sorted(block for block in blocks if f"{block[0]}_{block[1]}" not in done)
    print(len(found), "scenes", len(todo), "of", len(blocks), "blocks", flush=True)
    uses = Counter(path for block in todo for path in scenes_of(*block, found).values())
    tiles = 0
    with ProcessPoolExecutor(options.workers, mp_context=multiprocessing.get_context("spawn")) as pool:
        jobs = {pool.submit(build_block, options.output, *block, found): block for block in todo}
        for count, job in enumerate(as_completed(jobs), 1):
            tiles += job.result()
            with record.open("a") as target:
                target.write("{}_{}\n".format(*jobs[job]))
            for path in scenes_of(*jobs[job], found).values():
                uses[path] -= 1
                if uses[path] == 0:
                    kept_path(path).unlink(missing_ok=True)
            if count % 5 == 0:
                print(count, "of", len(todo), "blocks", tiles, "tiles", flush=True)
            if shutil.disk_usage(options.output).free < SMALLEST_FREE_BYTES:
                pool.shutdown(cancel_futures=True)
                raise SystemExit("STOP: disk almost full")
    build_parents(options.output, options.workers)
    metadata = {
        "source": "ESA WorldCover Sentinel-2 RGBNIR yearly median composite 2021 v200, 10 m, read at 160 m; "
                  "reflectance times 2 in sRGB; missing pixels filled from the nearest ground",
        "attribution": "Cor do chão no mundo: ESA WorldCover 2021, com dados Copernicus Sentinel modificados (CC BY 4.0)",
        "license": "CC-BY-4.0",
        "tile_pixels": PIXELS,
        "max_level": FINEST,
    }
    (options.output / "metadata.json").write_text(json.dumps(metadata, ensure_ascii=False, indent=2), encoding="utf-8")
    print("done", flush=True)


if __name__ == "__main__":
    main()
