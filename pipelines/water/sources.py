import json
import math
import threading
import zipfile
import zlib
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

import numpy as np
import rasterio
from rasterio.windows import Window

from paths import CLASSIFIED, COPERNICUS, DATA

LAND, OCEAN, LAKE, RIVER, UNKNOWN = 0, 1, 2, 3, 255
TILE_CELLS = 256
WORKERS = 2

GEBCO_ROWS, GEBCO_COLUMNS = 43200, 86400
GEBCO_FILE_CELLS = 21600
GEBCO_CELLS_PER_DEGREE = 240
WBM_PIXELS = 3600
SHORELINE_REFINEMENT = 3
SHORELINE_UNCHANGED = 254


@dataclass(frozen=True)
class Source:
    read: Callable
    pixels_per_degree: int
    row_offset: float
    column_offset: float

    def spacing(self, level: int) -> float:
        return self.pixels_per_degree * 180 / (TILE_CELLS * 2**level)


def open_gebco(archive: Path) -> dict:
    with zipfile.ZipFile(archive) as contents:
        names = [name for name in contents.namelist() if name.endswith(".tif")]
    datasets = {}
    for name in names:
        dataset = rasterio.open(f"zip+file://{archive.resolve()}!{name}")
        if dataset.shape != (GEBCO_FILE_CELLS, GEBCO_FILE_CELLS):
            raise SystemExit(f"Formato inesperado: {name}")
        datasets[round((90 - dataset.bounds.top) / 90), round((dataset.bounds.left + 180) / 90)] = dataset
    if len(datasets) != 8:
        raise SystemExit(f"Esperados 8 arquivos GeoTIFF, encontrados {len(datasets)}.")
    return datasets


def read_gebco(datasets: dict, first_row: int, rows: int) -> np.ndarray:
    half = first_row // GEBCO_FILE_CELLS
    window = Window(0, first_row - half * GEBCO_FILE_CELLS, GEBCO_FILE_CELLS, rows)
    return np.concatenate([datasets[half, column].read(1, window=window) for column in range(4)], axis=1)


def classified_source() -> Source:

    local = threading.local()

    def read(top: int, bottom: int, left: int, right: int) -> np.ndarray:
        if not hasattr(local, "dataset"):
            local.dataset = rasterio.open(CLASSIFIED)
        top, bottom = max(top, 0), min(bottom, GEBCO_ROWS)
        parts = []
        while left < right:
            start = left % GEBCO_COLUMNS
            width = min(right - left, GEBCO_COLUMNS - start)
            parts.append(local.dataset.read(1, window=Window(start, top, width, bottom - top)))
            left += width
        return np.concatenate(parts, axis=1)

    return Source(read, GEBCO_CELLS_PER_DEGREE, 0.0, 0.0)


def region_names() -> list[str]:
    return sorted(path.parents[1].name for path in (DATA / "regions").glob("*/terrain/metadata.json"))


def region_terrain(name: str) -> tuple[dict, dict[int, list[tuple[int, int]]]]:
    folder = DATA / "regions" / name / "terrain"
    metadata = json.loads((folder / "metadata.json").read_text())
    levels = range(metadata["min_level"], metadata["max_level"] + 1)
    tiles = {
        level: sorted((int(path.parent.name), int(path.stem)) for path in (folder / str(level)).glob("*/*.bin"))
        for level in levels
    }
    return metadata, tiles


def cell_name(south: int, west: int) -> str:
    latitude = f"{'S' if south < 0 else 'N'}{abs(south):02}_00"
    longitude = f"{'W' if west < 0 else 'E'}{abs(west):03}_00"
    return f"Copernicus_DSM_COG_10_{latitude}_{longitude}"


def copernicus_source(tiles: dict[int, list[tuple[int, int]]]) -> tuple[Source, list[tuple[int, int]]]:
    margin = 1 / 60
    west = min(x * 180 / 2**level for level, group in tiles.items() for x, _ in group) - 180 - margin
    east = max((x + 1) * 180 / 2**level for level, group in tiles.items() for x, _ in group) - 180 + margin
    north = 90 - min(y * 180 / 2**level for level, group in tiles.items() for _, y in group) + margin
    south = 90 - max((y + 1) * 180 / 2**level for level, group in tiles.items() for _, y in group) - margin
    west, south, east, north = math.floor(west), math.floor(south), math.ceil(east), math.ceil(north)

    mosaic = np.full(((north - south) * WBM_PIXELS, (east - west) * WBM_PIXELS), OCEAN, np.uint8)
    absent = []
    for row in range(north - south):
        for column in range(east - west):
            name = cell_name(north - row - 1, west + column)
            if not (COPERNICUS / f"{name}_DEM.tif").exists():
                print(f"{name}: célula ausente do acervo, tratada como oceano", flush=True)
                absent.append((north - row - 1, west + column))
                continue
            with rasterio.open(COPERNICUS / f"{name}_WBM.tif") as dataset:
                corner = (west + column - 0.5 / WBM_PIXELS, north - row + 0.5 / WBM_PIXELS)
                if dataset.shape != (WBM_PIXELS, WBM_PIXELS) or not np.allclose(
                    dataset.transform * (0, 0), corner, atol=1e-9
                ):
                    raise SystemExit(f"Georreferência inesperada: {name}")
                values = dataset.read(1)
            if values.max() > RIVER:
                raise SystemExit(f"Classe inesperada em {name}: {values.max()}")
            top, left = row * WBM_PIXELS, column * WBM_PIXELS
            mosaic[top : top + WBM_PIXELS, left : left + WBM_PIXELS] = values

    def read(top: int, bottom: int, left: int, right: int) -> np.ndarray:
        return mosaic[top:bottom, left:right]

    source = Source(read, WBM_PIXELS, 0.5 - (90 - north) * WBM_PIXELS, 0.5 - (180 + west) * WBM_PIXELS)
    return source, absent


def shoreline_path(name: str) -> Path:
    return DATA / "regions" / name / "water" / "shoreline.tif"


def shoreline_source(name: str, original: Source) -> Source:
    scale = SHORELINE_REFINEMENT
    row_offset, column_offset = original.row_offset * scale, original.column_offset * scale
    pixels_per_degree = original.pixels_per_degree * scale
    with rasterio.open(shoreline_path(name)) as dataset:
        corrected = dataset.read(1)
        west, north = dataset.transform * (0, 0)
    first_row = round((90 - north) * pixels_per_degree + row_offset)
    first_column = round((west + 180) * pixels_per_degree + column_offset)

    def read(top: int, bottom: int, left: int, right: int) -> np.ndarray:
        coarse_top, coarse_left = top // scale, left // scale
        coarse = original.read(coarse_top, -(-bottom // scale), coarse_left, -(-right // scale))
        fine = coarse.repeat(scale, axis=0).repeat(scale, axis=1)
        inside = top - coarse_top * scale, left - coarse_left * scale
        pixels = fine[inside[0] : inside[0] + bottom - top, inside[1] : inside[1] + right - left]
        rows = slice(max(top, first_row), min(bottom, first_row + corrected.shape[0]))
        columns = slice(max(left, first_column), min(right, first_column + corrected.shape[1]))
        if rows.start < rows.stop and columns.start < columns.stop:
            patch = corrected[
                rows.start - first_row : rows.stop - first_row, columns.start - first_column : columns.stop - first_column
            ]
            target = pixels[rows.start - top : rows.stop - top, columns.start - left : columns.stop - left]
            np.copyto(target, patch, where=patch != SHORELINE_UNCHANGED)
        return pixels

    return Source(read, pixels_per_degree, row_offset, column_offset)


def region_heights(name: str, level: int, x: int, y: int) -> np.ndarray:
    content = (DATA / "regions" / name / "terrain" / str(level) / str(x) / f"{y}.bin").read_bytes()
    return np.frombuffer(zlib.decompress(content), "<i2").reshape(TILE_CELLS + 1, TILE_CELLS + 1)
