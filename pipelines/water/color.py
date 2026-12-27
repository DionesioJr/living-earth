import os
import sys
import tempfile
import warnings
from pathlib import Path

import numpy as np
import rasterio
from PIL import Image
from rasterio.enums import Resampling
from rasterio.transform import from_bounds
from rasterio.warp import reproject

from shelter import REEF_BOUNDS, REEF_SIZE, barriers, distance_field, exposure

ASSETS = Path(__file__).resolve().parents[2] / "assets" / "water"
CACHE = Path(tempfile.gettempdir()) / "earth_water_color"
BOUNDS = (-35.22, -8.28, -34.66, -7.72)
FINE_SIDE = 3072
SIDE = 1024
SCENES = [
    "S2B_25MBM_20250416_0_L2A",
    "S2A_25MBM_20260707_0_L2A",
    "S2A_25MBM_20240715_0_L2A",
    "S2B_25MBM_20240829_0_L2A",
    "S2A_25MBM_20250324_0_L2A",
]
BANDS = ["B04", "B03", "B02", "B08"]
CLOUD_CLASSES = [0, 1, 2, 3, 7, 8, 9, 10, 11]
NDWI_ABOVE = 0.05
BRIGHTEST_WATER = 0.16
BRIGHTEST_INFRARED = 0.09
WATER_SHARE_OF_BLOCK = 0.3
FULL_SCALE = 0.25
os.environ.update(
    {
        "GDAL_DISABLE_READDIR_ON_OPEN": "EMPTY_DIR",
        "GDAL_HTTP_MAX_RETRY": "3",
        "GDAL_HTTP_RETRY_DELAY": "3",
        "GDAL_HTTP_USERAGENT": "earth-water-color-pipeline/1.0",
    }
)


def url(scene, band):
    _, grid, date, *_ = scene.split("_")
    folder = f"{grid[:2]}/{grid[2]}/{grid[3:]}/{date[:4]}/{int(date[4:6])}/{scene}"
    return f"/vsicurl/https://sentinel-cogs.s3.us-west-2.amazonaws.com/sentinel-s2-l2a-cogs/{folder}/{band}.tif"


def read(scene, band, resampling):
    found = np.zeros((FINE_SIDE, FINE_SIDE), np.float32)
    with rasterio.open(url(scene, band)) as source:
        reproject(
            source=rasterio.band(source, 1),
            destination=found,
            dst_transform=from_bounds(*BOUNDS, FINE_SIDE, FINE_SIDE),
            dst_crs="EPSG:4326",
            resampling=resampling,
        )
    return found


def observe(scene):
    red, green, blue, infrared = [
        np.clip(read(scene, band, Resampling.average) / 10000.0, 0.0, 1.0)
        for band in BANDS
    ]
    classes = read(scene, "SCL", Resampling.nearest)
    wetness = (green - infrared) / np.maximum(green + infrared, 1e-4)
    is_water = (
        (wetness > NDWI_ABOVE)
        & (green < BRIGHTEST_WATER)
        & (infrared < BRIGHTEST_INFRARED)
        & ~np.isin(classes, CLOUD_CLASSES)
    )
    colors = np.stack([red, green, blue], axis=-1)
    colors[~is_water] = np.nan
    return colors


def block_mean(colors):
    factor = FINE_SIDE // SIDE
    blocks = colors.reshape(SIDE, factor, SIDE, factor, 3)
    known = ~np.isnan(blocks)
    total = np.where(known, blocks, 0.0).sum(axis=(1, 3))
    count = known.sum(axis=(1, 3))
    return np.where(count > factor * factor * WATER_SHARE_OF_BLOCK, total / np.maximum(count, 1), np.nan)


def neighbours(colors, offsets):
    padded = np.pad(colors, ((1, 1), (1, 1), (0, 0)), mode="edge")
    return [padded[1 + i : SIDE + 1 + i, 1 + j : SIDE + 1 + j] for i, j in offsets]


def spread_into_land(colors):
    filled = colors.copy()
    while np.isnan(filled).any():
        around = np.stack(neighbours(filled, ((0, 1), (0, -1), (1, 0), (-1, 0))))
        with warnings.catch_warnings():
            warnings.simplefilter("ignore", RuntimeWarning)
            found = np.nanmean(around, axis=0)
        grow = np.isnan(filled) & ~np.isnan(found)
        filled[grow] = found[grow]
    return filled


def smooth(colors, passes):
    offsets = [(i, j) for i in (-1, 0, 1) for j in (-1, 0, 1)]
    for _ in range(passes):
        colors = sum(
            part * (2 - abs(i)) * (2 - abs(j))
            for (i, j), part in zip(offsets, neighbours(colors, offsets))
        ) / 16.0
    return colors


def composite():
    stored = CACHE / f"median_{'_'.join(map(str, BOUNDS))}.npy"
    if not stored.exists():
        stack = []
        for scene in SCENES:
            print(scene, file=sys.stderr, flush=True)
            stack.append(observe(scene))
        with np.errstate(all="ignore"), warnings.catch_warnings():
            warnings.simplefilter("ignore", RuntimeWarning)
            np.save(stored, np.nanmedian(np.stack(stack), axis=0))
    return np.load(stored)


def main():
    CACHE.mkdir(exist_ok=True)
    median = composite()
    lines = barriers(CACHE / "barriers.json")
    colors = smooth(spread_into_land(block_mean(median)), 8)
    water = ~np.isnan(median[..., 0])
    open_water = smooth(exposure(water, BOUNDS, [line for _, line in lines], SIDE)[..., None], 1)
    encoded = np.sqrt(np.clip(colors / FULL_SCALE, 0.0, 1.0))
    layers = np.dstack([encoded, open_water])
    ASSETS.mkdir(parents=True, exist_ok=True)
    Image.fromarray(np.round(layers * 255.0).astype(np.uint8), "RGBA").save(
        ASSETS / "recife_water_color.png", optimize=True
    )
    reefs = [line for kind, line in lines if kind == "reef"]
    Image.fromarray(distance_field(reefs, REEF_BOUNDS, REEF_SIZE), "L").save(
        ASSETS / "recife_reef_distance.png", optimize=True
    )


main()
