# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy>=2", "pyproj>=3.7", "rasterio>=1.4", "scipy>=1.14", "shapely>=2.1"]
# ///
import argparse
import math
import time
from collections import defaultdict
from collections.abc import Callable
from concurrent.futures import ProcessPoolExecutor, as_completed
from itertools import groupby
from pathlib import Path

import numpy
import rasterio
import shapely
from affine import Affine
from rasterio.enums import Resampling
from rasterio.vrt import WarpedVRT
from rasterio.windows import Window, from_bounds
from scipy import ndimage

from outlines import cells_per_pixel, labels, polygons_of, read_buildings, tile_center, tiles_of
from reference import reference_grid
from scenes import CBERS_SCENES, CRS, REGIONS, SENTINEL_SCENES, buildings_path, cbers_url, sentinel_url

MARGIN_M = 30.0
LARGEST_SHIFT_M = 24.0
PEAK_RADIUS_M = 6.0
LARGEST_LOCAL_CHANGE_M = 6.0
NEIGHBORS = 3
ALIGNMENT_TILES = 60
ALIGNMENT_STEP = 10
GROUP_TILES = 6
FEWEST_BUILDINGS = 50
FEWEST_CLEAR = 0.1
BLOCK = 512
CLEAREST_PEAK = 1.15
DARKEST_ROOF = 0.045
GREEN_EXCESS = 0.10
PLANTS_NDVI = 0.35
WORKERS = 4
READ_ATTEMPTS = 40
RETRY_SECONDS = 8


ACTIVE: dict[str, "Scene"] = {}


def patiently[Result](read: Callable[[], Result]) -> Result:
    for attempt in range(READ_ATTEMPTS):
        try:
            return read()
        except rasterio.errors.RasterioIOError:
            if attempt == READ_ATTEMPTS - 1:
                raise
            time.sleep(RETRY_SECONDS)


class Scene:
    def __init__(self, region: str, name: str, cache: Path):
        self.name = name
        self.opened = {}
        self.loaded = None
        self.is_sentinel = name.startswith("S2")
        self.grid = reference_grid(region)[0]
        with numpy.load(cache / region / "reference.npz") as stored:
            red, near_infrared = stored["reference"][[0, 3]]
        self.ndvi = (near_infrared - red) / (near_infrared + red)
        if not self.is_sentinel:
            with numpy.load(cache / region / f"calibration_{name}.npz") as stored:
                self.gain = stored["gain"]
                self.haze = stored["haze"]
                self.clear = stored["clear"]

    def covers(self, polygons: numpy.ndarray) -> bool:
        if self.is_sentinel:
            return True
        west, south, east, north = shapely.total_bounds(polygons)
        columns, rows = ~self.grid * (numpy.array([west, east]), numpy.array([north, south]))
        area = self.clear[max(int(rows[0]), 0) : int(rows[1]) + 1, max(int(columns[0]), 0) : int(columns[1]) + 1]
        return bool(area.any())

    def read(self, polygons: numpy.ndarray) -> tuple[numpy.ndarray, Affine] | None:
        west, south, east, north = shapely.total_bounds(polygons)
        bounds = west - MARGIN_M, south - MARGIN_M, east + MARGIN_M, north + MARGIN_M
        if self.is_sentinel:
            bands = [self.window(sentinel_url(self.name, band), bounds) for band in ("B04", "B03", "B02", "SCL")]
            if any(band is None for band in bands):
                return None
            image, transform = numpy.concatenate([band for band, _ in bands[:3]]), bands[0][1]
            rows, columns = numpy.indices(image.shape[1:])
            x, y = transform * (columns + 0.5, rows + 0.5)
            inner, outer = ~bands[3][1] * (x, y)
            classes = bands[3][0][0]
            row = numpy.clip(outer.astype(int), 0, classes.shape[0] - 1)
            column = numpy.clip(inner.astype(int), 0, classes.shape[1] - 1)
            values = image.astype(numpy.float32) * 1e-4
            values[:, ~numpy.isin(classes[row, column], (4, 5, 6, 7, 2))] = numpy.nan
            return values, transform
        found = self.crop(bounds) if self.loaded else self.window(cbers_url(self.name), bounds)
        if found is None or not found[0].any():
            return None
        return found[0].astype(numpy.float32), found[1]

    def load(self, areas: list[numpy.ndarray]) -> None:
        url = cbers_url(self.name)
        source = self.open(url)
        needed = set()
        for west, south, east, north in areas:
            left, top = ~source.transform * (west - MARGIN_M, north + MARGIN_M)
            right, bottom = ~source.transform * (east + MARGIN_M, south - MARGIN_M)
            for row in range(max(int(top // BLOCK), 0), min(int(bottom // BLOCK) + 1, math.ceil(source.height / BLOCK))):
                for column in range(max(int(left // BLOCK), 0), min(int(right // BLOCK) + 1, math.ceil(source.width / BLOCK))):
                    needed.add((row, column))
        needed = {block for block in needed if self.is_clear(source.transform, block)}
        self.loaded = None
        if not needed:
            return
        rows, columns = zip(*needed)
        first_row, first_column = min(rows), min(columns)
        shape = (max(rows) - first_row + 1) * BLOCK, (max(columns) - first_column + 1) * BLOCK
        image = numpy.zeros((3, *shape), dtype=numpy.uint8)
        for row in sorted(set(rows)):
            wanted = sorted(column for found, column in needed if found == row)
            for _, run in groupby(enumerate(wanted), key=lambda pair: pair[1] - pair[0]):
                run = [column for _, column in run]
                window = Window(run[0] * BLOCK, row * BLOCK, len(run) * BLOCK, BLOCK)
                window = window.intersection(Window(0, 0, source.width, source.height))
                found = patiently(lambda: source.read(window=window))
                top, left = (row - first_row) * BLOCK, (run[0] - first_column) * BLOCK
                image[:, top : top + found.shape[1], left : left + found.shape[2]] = found
        self.loaded = image, source.transform * Affine.translation(first_column * BLOCK, first_row * BLOCK)

    def is_clear(self, transform: Affine, block: tuple[int, int]) -> bool:
        corners = transform * (numpy.array([block[1], block[1] + 1]) * BLOCK, numpy.array([block[0], block[0] + 1]) * BLOCK)
        columns, rows = ~self.grid * corners
        area = self.clear[max(int(rows[0]), 0) : int(rows[1]) + 1, max(int(columns[0]), 0) : int(columns[1]) + 1]
        return area.size > 0 and area.mean() > FEWEST_CLEAR

    def crop(self, bounds: tuple[float, ...]) -> tuple[numpy.ndarray, Affine] | None:
        image, transform = self.loaded
        area = from_bounds(*bounds, transform).round_offsets().round_lengths()
        try:
            area = area.intersection(Window(0, 0, image.shape[2], image.shape[1]))
        except rasterio.errors.WindowError:
            return None
        rows, columns = area.toslices()
        return image[:, rows, columns], transform * Affine.translation(area.col_off, area.row_off)

    def window(self, url: str, bounds: tuple[float, ...]) -> tuple[numpy.ndarray, Affine] | None:
        source = self.open(url)
        area = from_bounds(*bounds, source.transform).round_offsets().round_lengths()
        try:
            area = area.intersection(Window(0, 0, source.width, source.height))
        except rasterio.errors.WindowError:
            return None
        return patiently(lambda: source.read(window=area)), source.window_transform(area)

    def open(self, url: str) -> rasterio.DatasetReader:
        if url not in self.opened:
            source = patiently(lambda: rasterio.open(url))
            same = source.crs == rasterio.crs.CRS.from_string(CRS)
            self.opened[url] = source if same else WarpedVRT(source, crs=CRS, resampling=Resampling.nearest)
        return self.opened[url]

    def reflectance(self, image: numpy.ndarray, transform: Affine) -> tuple[numpy.ndarray, numpy.ndarray]:
        rows, columns = numpy.indices(image.shape[1:])
        x, y = transform * (columns + 0.5, rows + 0.5)
        column, row = ~self.grid * (x, y)
        row = numpy.clip(row.astype(int), 0, self.ndvi.shape[0] - 1)
        column = numpy.clip(column.astype(int), 0, self.ndvi.shape[1] - 1)
        if self.is_sentinel:
            values = image
            clear = numpy.isfinite(image).all(axis=0)
        else:
            values = self.gain[:, 0, None, None] * image + self.gain[:, 1, None, None] + self.haze[:, row, column]
            clear = self.clear[row, column] & (image.min(axis=0) > 0)
        brightness = values.mean(axis=0)
        greenness = values[1] - (values[0] + values[2]) / 2
        plants = (greenness > GREEN_EXCESS * brightness) & (self.ndvi[row, column] > PLANTS_NDVI)
        return values, clear & (brightness > DARKEST_ROOF) & ~plants


def edges(values: numpy.ndarray) -> numpy.ndarray:
    strength = numpy.hypot(*numpy.gradient(ndimage.gaussian_filter(values.astype(numpy.float32), 0.7)))
    strength = numpy.minimum(strength, numpy.percentile(strength, 95))
    return (strength - strength.mean()) / (strength.std() + 1e-6)


def align(region: str, tile: tuple[int, int]) -> tuple[float, ...] | None:
    scene, polygons = ACTIVE["scene"], polygons_of(read_buildings(region, tile))
    found = scene.read(polygons) if scene.covers(polygons) else None
    if found is None:
        return None
    image, transform = found
    measured = measure_shift(polygons, image, transform, scene.reflectance(image, transform)[1])
    return (*tile_center(tile), *measured) if measured else None


def measure_shift(
    polygons: numpy.ndarray, image: numpy.ndarray, transform: Affine, usable: numpy.ndarray
) -> tuple[float, float, float] | None:
    if usable.mean() < 0.5:
        return None
    drawn = labels(polygons, transform, image.shape[1:], 0.0) > 0
    cells = cells_per_pixel(transform)
    drawn = drawn.reshape(image.shape[1], cells, image.shape[2], cells).mean(axis=(1, 3))
    spectrum = numpy.fft.rfft2(edges(numpy.nan_to_num(image).mean(axis=0))) * numpy.conj(numpy.fft.rfft2(edges(drawn)))
    match = numpy.fft.irfft2(spectrum, image.shape[1:]) / drawn.size
    pixel = transform.a
    farthest = int(numpy.ceil(LARGEST_SHIFT_M / pixel)) + 1
    if min(match.shape) < 4 * farthest:
        return None
    reach = range(-farthest, farthest + 1)
    near = ndimage.gaussian_filter(match[numpy.ix_(reach, reach)], 0.6)
    row, column = numpy.unravel_index(near.argmax(), near.shape)
    if not (0 < row < near.shape[0] - 1 and 0 < column < near.shape[1] - 1):
        return None
    distant = near.copy()
    radius = int(numpy.ceil(PEAK_RADIUS_M / pixel))
    distant[max(row - radius, 0) : row + radius + 1, max(column - radius, 0) : column + radius + 1] = -1
    clarity = near[row, column] / max(distant.max(), 1e-3)
    fine = [
        (before - after) / (2 * (before - 2 * near[row, column] + after))
        for before, after in ((near[row - 1, column], near[row + 1, column]), (near[row, column - 1], near[row, column + 1]))
    ]
    down = (row - farthest + fine[0]) * pixel
    right = (column - farthest + fine[1]) * pixel
    return right, -down, clarity


def local_shifts(scene: Scene, wanted: dict[tuple[int, int], numpy.ndarray], drift: numpy.ndarray) -> dict:
    measured = {}
    for tile, polygons in wanted.items():
        found = scene.read(polygons)
        shift = measure_shift(polygons, *found, scene.reflectance(*found)[1]) if found else None
        if shift and shift[2] > CLEAREST_PEAK:
            measured[tile] = shift[:2]
    if measured:
        usual = numpy.median(list(measured.values()), axis=0)
        measured = {tile: shift for tile, shift in measured.items() if math.dist(shift, usual) < LARGEST_LOCAL_CHANGE_M}
    shifts = {}
    for tile in wanted:
        nearest = sorted(measured, key=lambda other: math.dist(tile, other))[:NEIGHBORS]
        around = [measured[other] for other in nearest]
        shifts[tile] = numpy.median(around, axis=0) if around else drift @ numpy.array([*tile_center(tile), 1.0])
    return shifts


def sample(scene: Scene, polygons: numpy.ndarray, shift: numpy.ndarray) -> numpy.ndarray | None:
    found = scene.read(polygons)
    if found is None:
        return None
    image, transform = found
    values, usable = scene.reflectance(image, transform)
    east, north = shift
    drawn = labels(polygons, Affine.translation(-east, -north) * transform, image.shape[1:], transform.a / 2)
    cells = cells_per_pixel(transform)
    values = values.repeat(cells, axis=1).repeat(cells, axis=2)
    usable = usable.repeat(cells, axis=0).repeat(cells, axis=1)
    count = len(polygons) + 1
    inside = numpy.bincount(drawn.ravel(), minlength=count)[1:]
    chosen = (drawn > 0) & usable
    owners = drawn[chosen]
    seen = numpy.bincount(owners, minlength=count)[1:]
    result = numpy.full((len(polygons), 6), numpy.nan, dtype=numpy.float32)
    result[:, 0] = seen
    result[:, 1] = seen / numpy.maximum(inside, 1)
    present = numpy.unique(owners)
    if len(present):
        for band in range(3):
            result[present - 1, 2 + band] = ndimage.median(values[band][chosen], owners, present)
        result[present - 1, 5] = ndimage.standard_deviation(values.mean(axis=0)[chosen], owners, present)
    return result


def fit_drift(measures: list[tuple[float, ...]]) -> numpy.ndarray:
    found = numpy.array([measure for measure in measures if measure and measure[4] > CLEAREST_PEAK]).reshape(-1, 5)
    if len(found) < 5:
        print("poucos blocos nítidos para medir o deslocamento, usado zero", flush=True)
        return numpy.zeros((2, 3))
    design = numpy.column_stack([found[:, 0], found[:, 1], numpy.ones(len(found))])
    kept = numpy.ones(len(found), dtype=bool)
    for _ in range(8):
        center = numpy.median(found[kept, 2:4], axis=0)
        if kept.sum() < 15:
            drift = numpy.array([[0, 0, center[0]], [0, 0, center[1]]])
        else:
            drift = numpy.linalg.lstsq(design[kept], found[kept, 2:4], rcond=None)[0].T
        distance = numpy.hypot(*(design @ drift.T - found[:, 2:4]).T)
        kept = distance < max(3.0, 1.5 * numpy.median(distance))
    print(
        f"deslocamento mediano {numpy.median(found[kept, 2:4], axis=0).round(1)} m, "
        f"resíduo {numpy.median(distance[kept]):.1f} m em {kept.sum()} de {len(found)} blocos",
        flush=True,
    )
    return drift


def prepare(region: str, name: str, cache: Path) -> None:
    ACTIVE["scene"] = Scene(region, name, cache)


def sample_group(region: str, tiles: list[tuple[int, int]], drift: numpy.ndarray) -> dict:
    scene, wanted = ACTIVE["scene"], {}
    for tile in tiles:
        buildings = read_buildings(region, tile)
        if scene.is_sentinel or len(buildings) >= FEWEST_BUILDINGS:
            polygons = polygons_of(buildings)
            if scene.covers(polygons):
                wanted[tile] = polygons
    if wanted and not scene.is_sentinel:
        scene.load([shapely.total_bounds(polygons) for polygons in wanted.values()])
        if scene.loaded is None:
            return {}
    shifts = local_shifts(scene, wanted, drift)
    sampled = {f"{x}_{y}": sample(scene, polygons, shifts[x, y]) for (x, y), polygons in wanted.items()}
    return {tile: values for tile, values in sampled.items() if values is not None}


def buildings_size(region: str, tile: tuple[int, int]) -> int:
    return (buildings_path(region) / str(tile[0]) / f"{tile[1]}.bin").stat().st_size


def process(region: str, name: str, cache: Path) -> None:
    path = cache / region / f"sampled_{name}.npz"
    if path.exists():
        return
    tiles = tiles_of(region)
    groups = defaultdict(list)
    for x, y in tiles:
        groups[x // GROUP_TILES, y // GROUP_TILES].append((x, y))
    parts = cache / region / f"parts_{name}"
    parts.mkdir(exist_ok=True)
    print(name, flush=True)
    with ProcessPoolExecutor(WORKERS, initializer=prepare, initargs=(region, name, cache)) as workers:
        drift_path = cache / region / f"drift_{name}.npy"
        if not drift_path.exists():
            largest = sorted(tiles, key=lambda tile: -buildings_size(region, tile))[: ALIGNMENT_TILES * ALIGNMENT_STEP]
            candidates = largest[::ALIGNMENT_STEP] if len(tiles) > ALIGNMENT_TILES * ALIGNMENT_STEP else largest
            jobs = [workers.submit(align, region, tile) for tile in candidates]
            numpy.save(drift_path, fit_drift([job.result() for job in jobs]))
        drift = numpy.load(drift_path)
        pending = {key: group for key, group in groups.items() if not (parts / f"{key[0]}_{key[1]}.npz").exists()}
        jobs = {workers.submit(sample_group, region, group, drift): key for key, group in pending.items()}
        for done, job in enumerate(as_completed(jobs), 1):
            column, row = jobs[job]
            numpy.savez(parts / f"{column}_{row}.npz", **job.result())
            if done % 10 == 0:
                print(f"{done} de {len(jobs)} grupos", flush=True)
    results = {}
    for part in parts.glob("*.npz"):
        with numpy.load(part) as stored:
            results |= {tile: stored[tile] for tile in stored.files}
    numpy.savez(path, **results)
    print(f"{name}: {len(results)} blocos com imagem", flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="Mede a cor dentro de cada contorno em cada cena de satélite.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--cache", type=Path, required=True, help="pasta de arquivos intermediários")
    parser.add_argument("--scene", help="processa só esta cena")
    options = parser.parse_args()
    names = CBERS_SCENES[options.region] or SENTINEL_SCENES[options.region]
    for name in [options.scene] if options.scene else names:
        process(options.region, name, options.cache)


if __name__ == "__main__":
    main()
