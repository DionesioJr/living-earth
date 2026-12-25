import threading
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

import numpy
import rasterio
from rasterio.enums import Resampling
from rasterio.vrt import WarpedVRT
from rasterio.windows import Window

from grid import Area

from sample import edges, patiently
from scenes import cbers_url

PATCH = 1024
SEARCH_PIXELS = 12
CLEAREST_PEAK = 1.1
READERS = 10


def cached_scene(area: Area, scene: str, work: Path) -> numpy.ndarray:
    path = work / f"{area.name}_{scene}.npy"
    if not path.exists():
        partial = path.with_name("partial_" + path.name)
        image = numpy.lib.format.open_memmap(partial, "w+", numpy.uint8, (3, area.height, area.width))
        local = threading.local()
        with ThreadPoolExecutor(READERS) as pool:
            jobs = {pool.submit(read_block, area, scene, local, block): block for block in area.blocks()}
            for number, job in enumerate(as_completed(jobs)):
                rows, columns = jobs[job]
                image[:, rows, columns] = job.result()
                print(f"{area.name} {scene}: bloco {number + 1} de {len(jobs)}", flush=True)
        image.flush()
        del image
        partial.replace(path)
    return numpy.load(path, mmap_mode="r")


def read_block(area: Area, scene: str, local: threading.local, block: tuple) -> numpy.ndarray:
    if not hasattr(local, "view"):
        options = {"crs": "EPSG:4326", "transform": area.transform, "width": area.width, "height": area.height}
        reduced = {} if area.name == "fine" else {"overview_level": 1}
        resampling = Resampling.bilinear if area.name == "fine" else Resampling.average
        local.source = patiently(lambda: rasterio.open(cbers_url(scene), **reduced))
        local.view = WarpedVRT(local.source, resampling=resampling, src_nodata=0, nodata=0, **options)
    window = Window.from_slices(*block)
    return patiently(lambda: local.view.read(window=window))


def patch_shift(image: numpy.ndarray, drawn: numpy.ndarray) -> tuple[float, int, int]:
    spectrum = numpy.fft.rfft2(edges(image)) * numpy.conj(numpy.fft.rfft2(edges(drawn)))
    match = numpy.fft.irfft2(spectrum, image.shape)
    reach = numpy.arange(-SEARCH_PIXELS, SEARCH_PIXELS + 1)
    near = match[numpy.ix_(reach, reach)]
    row, column = numpy.unravel_index(near.argmax(), near.shape)
    distant = near.copy()
    distant[max(row - 3, 0) : row + 4, max(column - 3, 0) : column + 4] = -numpy.inf
    clarity = near[row, column] / max(distant.max(), 1e-9)
    return clarity, int(reach[row]), int(reach[column])


def measured_shift(image: numpy.ndarray, buildings: numpy.ndarray) -> tuple[int, int]:
    patches = []
    for top in range(0, image.shape[1] - PATCH + 1, PATCH):
        for left in range(0, image.shape[2] - PATCH + 1, PATCH):
            window = slice(top, top + PATCH), slice(left, left + PATCH)
            drawn = buildings[window]
            if 0.15 < drawn.mean():
                patches.append((drawn.mean(), window))
    found = []
    for _, window in sorted(patches, key=lambda patch: -patch[0])[:30]:
        gray = image[(slice(None), *window)].astype(numpy.float32).mean(axis=0)
        if (gray > 0).mean() > 0.95:
            clarity, row, column = patch_shift(gray, buildings[window].astype(numpy.float32))
            if clarity > CLEAREST_PEAK and max(abs(row), abs(column)) < SEARCH_PIXELS:
                found.append((row, column))
    if len(found) < 4:
        return 0, 0
    row, column = numpy.median(found, axis=0).round().astype(int)
    print(f"deslocamento {row} linhas, {column} colunas em {len(found)} blocos", flush=True)
    return int(row), int(column)
