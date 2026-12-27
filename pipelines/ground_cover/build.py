# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "scipy>=1.14"]
# ///
import argparse
import json
import os
import sys
import zlib
from concurrent.futures import ThreadPoolExecutor
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path

os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "water"))

import numpy as np
import rasterio
from rasterio.enums import Resampling
from rasterio.features import rasterize
from rasterio.vrt import WarpedVRT
from rasterio.warp import reproject
from scipy import ndimage, sparse

from reference import SITES, traced
from shoreline import (
    CHUNK_ROWS, CLOUD_CLASSES, FEWEST_OBSERVATIONS, PIXELS_PER_DEGREE, REGIONS, SMALLEST_CLOUD_PIXELS,
    WATER_INDEX_THRESHOLD, grid, near, original_classes, read_with_retries, scene_properties, scene_url,
)
from sources import OCEAN, TILE_CELLS, WORKERS, region_terrain

_spec = spec_from_file_location("sand_download", Path(__file__).with_name("download.py"))
_sand = module_from_spec(_spec)
_spec.loader.exec_module(_sand)
DATA = _sand.DATA
openstreetmap_path = _sand.openstreetmap_path

REGIONS["joao_pessoa"] = {
    "bounds": (-34.98, -7.26, -34.79, -6.96),
    "scenes": [
        ('S2A_25MCM_20241212_0_L2A', 'S2A_25MCN_20241212_0_L2A', 'S2A_25MBM_20241212_0_L2A', 'S2A_25MBN_20241212_0_L2A'),
        ('S2A_25MCM_20250910_0_L2A', 'S2A_25MCN_20250910_1_L2A', 'S2A_25MBM_20250910_0_L2A', 'S2A_25MBN_20250910_1_L2A'),
        ('S2A_25MCM_20260915_0_L2A', 'S2A_25MCN_20260915_0_L2A', 'S2A_25MBM_20260915_0_L2A', 'S2A_25MBN_20260915_0_L2A'),
        ('S2A_25MCM_20261204_0_L2A', 'S2A_25MCN_20261204_0_L2A', 'S2A_25MBM_20261204_0_L2A', 'S2A_25MBN_20261204_0_L2A'),
        ('S2B_25MBM_20250416_0_L2A', 'S2B_25MBN_20250416_0_L2A', 'S2B_25MCM_20250416_0_L2A', 'S2B_25MCN_20250416_0_L2A'),
        ('S2B_25MCM_20250426_0_L2A', 'S2B_25MCN_20250426_0_L2A', 'S2B_25MBM_20250426_0_L2A', 'S2B_25MBN_20250426_0_L2A'),
        ('S2B_25MCM_20261127_0_L2A', 'S2B_25MCN_20261127_0_L2A', 'S2B_25MBM_20261127_0_L2A', 'S2B_25MBN_20261127_0_L2A'),
        ('S2C_25MCM_20250322_0_L2A', 'S2C_25MCN_20250322_0_L2A', 'S2C_25MBM_20250322_0_L2A', 'S2C_25MBN_20250322_0_L2A'),
        ('S2C_25MCM_20250730_0_L2A', 'S2C_25MCN_20250730_0_L2A', 'S2C_25MBM_20250730_0_L2A', 'S2C_25MBN_20250730_0_L2A'),
    ],
    "reference": (),
}

WORK = Path.home() / "earth-ground-cover-work"
BANDS = ("B02", "B03", "B04", "B08", "B11", "SCL")
BAND_SCALE = 10_000
AREA_PIXELS = 40
SMALLEST_SEA_PIXELS = 2_000
OPEN_SEA_WATER_SHARE = 0.9
MOST_WATER_SHARE = 0.9
LOWEST_RED = 0.15
LOWEST_RED_TO_BLUE = 1.2
HIGHEST_SWIR_TO_RED = 1.3
HIGHEST_VEGETATION_INDEX = 0.2
HIGHEST_MAPPED_VEGETATION_INDEX = 0.25
SEA_REACH_PIXELS = 10
MAPPED_SEA_REACH_PIXELS = 30
SHORE_TOUCH_PIXELS = 3
SMALLEST_PATCH_PIXELS = 20


def read_scenes(name: str, scenes: tuple[str, ...], area: np.ndarray, folder: Path) -> tuple[np.ndarray, str]:
    path = folder / f"{scenes[0]}.npz"
    if not path.exists():
        transform, (rows, columns) = grid(name)
        taken = min(scene_properties(scene)["datetime"] for scene in scenes)
        options = {"crs": "EPSG:4326", "transform": transform, "width": columns, "height": rows, "src_nodata": 0, "nodata": 0}
        mosaic = np.zeros((len(BANDS), rows, columns), np.uint16)
        for scene in scenes:
            for index, band in enumerate(BANDS):
                method = Resampling.nearest if band == "SCL" else Resampling.bilinear
                with rasterio.open(f"{scene_url(scene)}/{band}.tif") as source, WarpedVRT(source, resampling=method, **options) as warped:
                    for top in range(0, rows, CHUNK_ROWS):
                        used = np.flatnonzero(area[top : top + CHUNK_ROWS].any(axis=0))
                        if not len(used):
                            continue
                        rectangle = slice(top, min(top + CHUNK_ROWS, rows)), slice(used[0], used[-1] + 1)
                        pixels = read_with_retries(warped, rasterio.windows.Window.from_slices(*rectangle))
                        target = mosaic[index][rectangle]
                        np.copyto(target, pixels, where=target == 0)
        cloud = ndimage.binary_opening(
            np.isin(mosaic[-1], CLOUD_CLASSES), np.ones((SMALLEST_CLOUD_PIXELS, SMALLEST_CLOUD_PIXELS), bool)
        )
        mosaic[-1] = (mosaic[1] > 0) & ~cloud
        temporary = path.with_name("partial_" + path.name)
        np.savez_compressed(temporary, values=mosaic[:, area], taken=taken)
        temporary.replace(path)
        print(f"{scenes[0]}: lida", flush=True)
    stored = np.load(path)
    return stored["values"], str(stored["taken"])


def composite(name: str, area: np.ndarray, folder: Path) -> tuple[np.ndarray, np.ndarray, np.ndarray, list[str]]:
    with ThreadPoolExecutor(WORKERS) as pool:
        read = list(pool.map(lambda scenes: read_scenes(name, scenes, area, folder), REGIONS[name]["scenes"]))
    values = np.stack([values for values, _ in read])
    clear = values[:, -1] > 0
    reflectance = np.where(clear[:, None], values[:, :-1].astype(np.float32) / BAND_SCALE, np.nan)
    green, infrared = reflectance[:, 1], reflectance[:, 3]
    count = clear.sum(axis=0)
    water_share = ((green - infrared) / (green + infrared + 1e-4) > WATER_INDEX_THRESHOLD).sum(axis=0) / np.maximum(count, 1)
    median = np.zeros((len(BANDS) - 1, count.size), np.float32)
    known = count >= FEWEST_OBSERVATIONS
    median[:, known] = np.nanmedian(reflectance[:, :, known], axis=0)
    water_share[~known] = 1
    return median, water_share, known, [taken for _, taken in read]


def mapped_shapes(path: Path) -> tuple[list[dict], str]:
    content = json.loads(path.read_text())

    def ring(way: dict) -> list:
        return [(point["lon"], point["lat"]) for point in way.get("geometry", [])]

    shapes = []
    for element in content["elements"]:
        if element["type"] == "way":
            parts = [ring(element)]
        elif element["type"] == "relation":
            parts = joined([ring(member) for member in element["members"] if member.get("role") == "outer"])
        else:
            continue
        tags = element["tags"]
        is_road = "highway" in tags and tags.get("area") != "yes"
        for part in parts:
            if len(part) > 3 and part[0] == part[-1] and not is_road:
                shapes.append({"type": "Polygon", "coordinates": [part]})
            elif len(part) > 1 and ("man_made" in tags or "highway" in tags):
                shapes.append({"type": "LineString", "coordinates": part})
    return shapes, content["osm3s"]["timestamp_osm_base"]


def joined(lines: list[list]) -> list[list]:
    pending, rings = [line for line in lines if line], []
    while pending:
        line = pending.pop()
        while line[0] != line[-1]:
            found = next((other for other in pending if line[-1] in (other[0], other[-1])), None)
            if found is None:
                break
            pending.remove(found)
            line += found[1:] if found[0] == line[-1] else found[::-1][1:]
        rings.append(line)
    return rings


def large_patches(mask: np.ndarray, smallest: int, anchors: np.ndarray) -> np.ndarray:
    labels, count = ndimage.label(mask, np.ones((3, 3)))
    kept = np.zeros(count + 1, bool)
    kept[np.unique(labels[anchors & mask])] = True
    kept &= np.bincount(labels.ravel(), minlength=count + 1) >= smallest
    kept[0] = False
    return kept[labels]


def classify(name: str, work: Path) -> tuple[np.ndarray, dict]:
    folder = work / name
    folder.mkdir(parents=True, exist_ok=True)
    classes = original_classes(name)
    area = near(classes == OCEAN, AREA_PIXELS) & near(classes != OCEAN, AREA_PIXELS)
    median, water_share, known, taken = composite(name, area, folder)
    blue, green, red, infrared, shortwave = median
    vegetation = (infrared - red) / (infrared + red + 1e-4)
    spread = lambda values: fill(area, values)
    open_water = classes == OCEAN
    open_water[area] = np.where(known, water_share >= OPEN_SEA_WATER_SHARE, open_water[area])
    sea = large_patches(open_water, SMALLEST_SEA_PIXELS, classes == OCEAN)
    dry_enough = known & (water_share <= MOST_WATER_SHARE)
    bright = spread(
        dry_enough & (red > LOWEST_RED) & (red > LOWEST_RED_TO_BLUE * blue)
        & (shortwave < HIGHEST_SWIR_TO_RED * red) & (vegetation < HIGHEST_VEGETATION_INDEX)
    ) & near(sea, SEA_REACH_PIXELS)
    transform, shape = grid(name)
    built_shapes, built_at = mapped_shapes(openstreetmap_path(name, "openstreetmap_not_sand"))
    built = rasterize(built_shapes, shape, transform=transform, all_touched=True, dtype=np.uint8).astype(bool)
    bright &= ~built
    classified = large_patches(bright, SMALLEST_PATCH_PIXELS, near(sea, SHORE_TOUCH_PIXELS))
    polygons, mapped_at = mapped_shapes(openstreetmap_path(name))
    mapped = rasterize(polygons, shape, transform=transform, dtype=np.uint8).astype(bool)
    mapped &= spread(dry_enough & (vegetation < HIGHEST_MAPPED_VEGETATION_INDEX)) & near(sea, MAPPED_SEA_REACH_PIXELS)
    sand = classified | mapped
    dry = ndimage.binary_erosion(sand)[area] & known & (water_share == 0)
    color = [round(float(np.median(band[dry])), 4) for band in (red, green, blue)]
    quartiles = [np.percentile(band[dry], [25, 75]).round(4).tolist() for band in (red, green, blue)]
    intertidal = sand[area] & (water_share >= 0.4)
    tags = {
        "sentinel_2": [{"scenes": scenes, "taken": moment} for scenes, moment in zip(REGIONS[name]["scenes"], taken)],
        "openstreetmap": mapped_at,
        "openstreetmap_not_sand": built_at,
        "color_linear": color,
        "color_quartiles": quartiles,
        "color_pixels": int(dry.sum()),
        "intertidal_color": [round(float(np.median(band[intertidal])), 4) for band in (red, green, blue)],
    }
    return sand, tags


def fill(area: np.ndarray, values: np.ndarray) -> np.ndarray:
    full = np.zeros(area.shape, values.dtype)
    full[area] = values
    return full


def sand_path(name: str, regions: Path) -> Path:
    return regions / name / "ground_cover/sand.tif"


def write_sand(name: str, regions: Path, sand: np.ndarray, tags: dict) -> None:
    transform, (rows, columns) = grid(name)
    path = sand_path(name, regions)
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name("partial_" + path.name)
    profile = {
        "driver": "GTiff", "height": rows, "width": columns, "count": 1, "dtype": "uint8", "crs": "EPSG:4326",
        "transform": transform, "tiled": True, "compress": "deflate", "zlevel": 9,
    }
    with rasterio.open(temporary, "w", **profile) as dataset:
        dataset.write(sand.astype(np.uint8), 1)
        dataset.update_tags(build=json.dumps(tags))
    temporary.replace(path)


def node_weights(first_node: int, spacing: float, origin: float, pixels: int) -> sparse.csr_matrix:
    rows, columns, weights = [], [], []
    width = spacing * PIXELS_PER_DEGREE
    for index in range(TILE_CELLS + 1):
        low = ((first_node + index - 0.5) * spacing - origin) * PIXELS_PER_DEGREE
        found = np.arange(max(int(np.floor(low)), 0), min(int(np.ceil(low + width)), pixels))
        rows.append(np.full(found.size, index))
        columns.append(found)
        weights.append((np.minimum(found + 1, low + width) - np.maximum(found, low)) / width)
    return sparse.csr_matrix(
        (np.concatenate(weights), (np.concatenate(rows), np.concatenate(columns))), (TILE_CELLS + 1, pixels)
    )


def coverage(name: str, sand: sparse.csr_matrix, level: int, x: int, y: int) -> np.ndarray:
    transform, (rows, columns) = grid(name)
    spacing = 180 / 2**level / TILE_CELLS
    down = node_weights(y * TILE_CELLS, spacing, 90 - transform.f, rows)
    across = node_weights(x * TILE_CELLS, spacing, transform.c + 180, columns)
    return np.rint((down @ sand @ across.T).toarray() * 255).astype(np.uint8)


def write_atomically(path: Path, content: bytes) -> None:
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_bytes(content)
    temporary.replace(path)


def accuracy(name: str, regions: Path) -> dict:
    with rasterio.open(sand_path(name, regions)) as dataset:
        sand, transform = dataset.read(1), dataset.transform
    measured = {}
    for site, (region, _) in SITES.items():
        if region != name:
            continue
        real, real_transform = traced(site)
        found = np.zeros(real.shape, np.uint8)
        reproject(sand, found, src_transform=transform, src_crs="EPSG:4326", dst_transform=real_transform, dst_crs="EPSG:4326")
        found = found.astype(bool)
        measured[site] = {
            "sand_found": round(float((found & real).sum() / real.sum()), 3),
            "false_sand": round(float((found & ~ndimage.binary_dilation(real)).sum() / max(found.sum(), 1)), 3),
            "traced_pixels": int(real.sum()),
            "mapped_pixels": int(found.sum()),
        }
    return measured


def publish(name: str, regions: Path) -> None:
    with rasterio.open(sand_path(name, regions)) as dataset:
        sand = sparse.csr_matrix(dataset.read(1), dtype=np.float32)
        tags = json.loads(dataset.tags()["build"])
    terrain, tiles = region_terrain(name)
    output = regions / name / "ground_cover"
    for level, group in tiles.items():
        size = 0
        for x, y in group:
            (output / str(level) / str(x)).mkdir(parents=True, exist_ok=True)
            content = zlib.compress(coverage(name, sand, level, x, y).tobytes(), 9)
            write_atomically(output / str(level) / str(x) / f"{y}.bin", content)
            size += len(content)
        print(f"{name}, nível {level}: {len(group)} blocos, {size / 1e3:.0f} kB", flush=True)
    years = sorted({scene["taken"][:4] for scene in tags["sentinel_2"]})
    metadata = {
        "source": (
            "Beach sand: OpenStreetMap natural=beach and natural=sand polygons that are neither vegetated nor water "
            f"and lie within about {MAPPED_SEA_REACH_PIXELS * 10} m of the sea, joined with a classification of the median "
            f"clear surface reflectance of {len(tags['sentinel_2'])} Sentinel-2 L2A dates (red above {LOWEST_RED}, red above "
            f"{LOWEST_RED_TO_BLUE} times blue, SWIR below {HIGHEST_SWIR_TO_RED} times red, NDVI below "
            f"{HIGHEST_VEGETATION_INDEX}) within about {SEA_REACH_PIXELS * 10} m of the sea, patches of at least "
            f"{SMALLEST_PATCH_PIXELS} pixels of 10 m touching the shore. Node values are the share of the node cell "
            "covered by sand (0 to 255). The classification is dropped on OpenStreetMap ports, industry, construction "
            "sites, piers, quays, breakwaters, groynes, bare rock, squares, roads and buildings within 250 m of the coast"
        ),
        "attribution": (
            f"Areia das praias: dados Copernicus Sentinel modificados {years[0]}-{years[-1]}; © OpenStreetMap contributors"
        ),
        "license": (
            "Copernicus Sentinel data: free, full and open access with attribution, "
            "https://sentinels.copernicus.eu/documents/247904/690755/Sentinel_Data_Legal_Notice; "
            "OpenStreetMap: ODbL 1.0, https://www.openstreetmap.org/copyright"
        ),
        "data_timestamp": {key: tags[key] for key in ("sentinel_2", "openstreetmap", "openstreetmap_not_sand")},
        "color_linear": tags["color_linear"],
        "color_measurement": {
            "method": "median surface reflectance (B04, B03, B02) of inner sand pixels never classed as water, measured",
            "pixels": tags["color_pixels"],
            "quartiles_red_green_blue": tags["color_quartiles"],
            "intertidal_median_not_used": tags["intertidal_color"],
        },
        "limits": [
            "10 m satellite pixels: strips narrower than about 20 m are often missed",
            "sand hidden at high tide, in shadow or under trees is missed",
            "bare rock or bare ground right at the shore with the colour of sand can be taken for sand",
            "wet and dry sand have one colour: at 10 m the wet band is mixed with water",
            "river beaches and inland sand are left out",
            "port areas not mapped in OpenStreetMap, piers and moored ships can be taken for sand, seen at Suape",
            "thresholds were chosen looking at the traced sites below, so the accuracy is optimistic elsewhere",
        ],
        "accuracy": {
            "reference": "not measured: no sand was traced by eye in this region" if not REGIONS[name]["reference"] else (
                "sand traced by eye on a Sentinel-2 date left out of the classification "
                f"({', '.join(REGIONS[name]['reference'])}); not a field survey; false sand allows 1 pixel of slack"
            ),
            "sites": accuracy(name, regions),
        },
        "min_level": terrain["min_level"],
        "max_level": terrain["max_level"],
        "tile_samples": TILE_CELLS + 1,
        "encoding": "zlib-u8",
        "bounds": terrain["bounds"],
    }
    write_atomically(output / "metadata.json", (json.dumps(metadata, indent=2, ensure_ascii=False) + "\n").encode())
    print(json.dumps({"color_linear": tags["color_linear"], "intertidal": tags["intertidal_color"], **metadata["accuracy"]["sites"]}), flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera as máscaras de areia de praia das regiões.")
    parser.add_argument("regions", nargs="*", default=list(REGIONS))
    parser.add_argument("--work", type=Path, default=WORK)
    parser.add_argument("--regions-output", type=Path, default=DATA / "regions", help="pasta onde gravar as regiões")
    options = parser.parse_args()
    settings = {"GDAL_DISABLE_READDIR_ON_OPEN": "EMPTY_DIR", "GDAL_CACHEMAX": 256, "GDAL_HTTP_MAX_RETRY": 4, "GDAL_HTTP_TIMEOUT": 180}
    with rasterio.Env(**settings):
        for name in options.regions:
            write_sand(name, options.regions_output, *classify(name, options.work))
            publish(name, options.regions_output)


if __name__ == "__main__":
    main()
