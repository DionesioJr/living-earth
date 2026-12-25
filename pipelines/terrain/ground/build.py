# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "scipy>=1.14"]
# ///
import json
import math
import shutil
import zlib
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path

import numpy as np
from rasterio.features import rasterize
from rasterio.transform import Affine
from scipy.interpolate import LinearNDInterpolator
from scipy.ndimage import distance_transform_edt
from scipy.spatial import cKDTree

from ground_sources import read_building_ground, read_city_limits, sample_gedtm
from regions import DATA, REGIONS
from sources import CELL_PIXELS, read_copernicus, sample

REGIONAL_BUILD = Path(__file__).resolve().parents[1] / "regional/build.py"
specification = spec_from_file_location("regional_build", REGIONAL_BUILD)
regional = module_from_spec(specification)
specification.loader.exec_module(regional)

SURFACE = REGIONS["recife"]
OUTPUT = DATA / "regions/recife/terrain_ground"
WATER = DATA / "regions/recife/water"
WINDOW = (-35.04, -8.18, -34.84, -7.91)
MIN_LEVEL, MAX_LEVEL, TILE_CELLS = regional.MIN_LEVEL, regional.MAX_LEVEL, regional.TILE_CELLS
NODE_DEGREES = 180 / (TILE_CELLS * 2**MAX_LEVEL)
METERS_PER_DEGREE = 111_320
LONGITUDE_SCALE = math.cos(math.radians(8.05))
MEASURED_RADIUS, MODEL_RADIUS = 30, 120
CITY_FADE = 300
LAND = 0
GROUND_SOURCE = (
    "inside the municipality of Recife, ground height (MDT field) of 523547 buildings of Edificações 3D, "
    "Prefeitura do Recife, interpolated between buildings; more than 120 m from any building, GEDTM30 v1.2, "
    "a modelled estimate of the terrain, not a survey; both blended from 30 to 120 m; "
    "blended with Copernicus over 300 m outside the municipality"
)
GROUND_ATTRIBUTION = (
    "Prefeitura do Recife / EMPREL, Portal de Dados Abertos, Edificações 3D and Limites dos Bairros 2023 (ODbL). "
    "GEDTM30, OpenLandMap / OpenGeoHub, doi: 10.7717/peerj.19673 (CC BY 4.0)."
)
GROUND_LICENSE = "ODbL-1.0 (Recife), CC-BY-4.0 (GEDTM30), Copernicus DEM licence (GLO-30), GEBCO public domain"
GROUND_TIMESTAMP = "Edificações 3D file of 2023-09-18; GEDTM30 v1.2 for 2006-2015"


def fading_weight(distance: np.ndarray, full: float, none: float) -> np.ndarray:
    return np.clip((none - distance) / (none - full), 0, 1)


def window_nodes() -> tuple[np.ndarray, np.ndarray]:
    west, south, east, north = WINDOW
    scale = 2 ** (MAX_LEVEL - MIN_LEVEL)
    coarse = NODE_DEGREES * scale
    margin = regional.MAX_LEVEL_MARGIN
    first_row, last_row = math.floor((90 - north) / coarse), math.ceil((90 - south) / coarse)
    first_column, last_column = math.floor((west + 180) / coarse), math.ceil((east + 180) / coarse)
    rows = np.arange(first_row * scale - margin, last_row * scale + margin + 1)
    columns = np.arange(first_column * scale - margin, last_column * scale + margin + 1)
    return rows, columns


def window_tiles(rows: np.ndarray, columns: np.ndarray) -> list[tuple[int, int]]:
    return [
        (int(x), int(y))
        for x in range((columns[0] - 1) // TILE_CELLS, columns[-1] // TILE_CELLS + 1)
        for y in range((rows[0] - 1) // TILE_CELLS, rows[-1] // TILE_CELLS + 1)
    ]


def read_tile(folder: Path, kind: str, level: int, x: int, y: int) -> np.ndarray:
    content = zlib.decompress((folder / f"{level}/{x}/{y}.bin").read_bytes())
    return np.frombuffer(content, kind).reshape(TILE_CELLS + 1, TILE_CELLS + 1)


def overlap(tile: int, nodes: np.ndarray) -> tuple[slice, slice]:
    first, last = max(tile * TILE_CELLS, nodes[0]), min((tile + 1) * TILE_CELLS, nodes[-1])
    return (
        slice(int(first - tile * TILE_CELLS), int(last - tile * TILE_CELLS) + 1),
        slice(int(first - nodes[0]), int(last - nodes[0]) + 1),
    )


def read_nodes(folder: Path, kind: str, rows: np.ndarray, columns: np.ndarray) -> np.ndarray:
    values = np.empty((rows.size, columns.size), kind)
    for x, y in window_tiles(rows, columns):
        (tile_rows, node_rows), (tile_columns, node_columns) = overlap(y, rows), overlap(x, columns)
        values[node_rows, node_columns] = read_tile(folder, kind, MAX_LEVEL, x, y)[tile_rows, tile_columns]
    return values


def surface_heights(published: np.ndarray, latitudes: np.ndarray, longitudes: np.ndarray) -> np.ndarray:
    copernicus = read_copernicus(SURFACE)[0]
    exact = sample(copernicus, (SURFACE.north - latitudes) * CELL_PIXELS, (longitudes - SURFACE.west) * CELL_PIXELS)
    return np.where(np.abs(exact - published) <= 0.51, exact, published)


def city_weight(rows: np.ndarray, columns: np.ndarray) -> np.ndarray:
    origin = (columns[0] - 0.5) * NODE_DEGREES - 180, 90 - (rows[0] - 0.5) * NODE_DEGREES
    transform = Affine(NODE_DEGREES, 0, origin[0], 0, -NODE_DEGREES, origin[1])
    inside = rasterize(read_city_limits(), (rows.size, columns.size), transform=transform, all_touched=True)
    distance = distance_transform_edt(inside == 0) * NODE_DEGREES * METERS_PER_DEGREE
    return fading_weight(distance, 0, CITY_FADE)


def ground_heights(points: np.ndarray, latitudes: np.ndarray, longitudes: np.ndarray) -> np.ndarray:
    scale = np.array([LONGITUDE_SCALE, 1]) * METERS_PER_DEGREE
    positions = points[:, :2] * scale
    grid = np.stack(np.meshgrid(longitudes, latitudes), axis=-1) * scale
    distance = cKDTree(positions).query(grid, workers=2)[0]
    measured = LinearNDInterpolator(positions, points[:, 2])(grid)
    west, south, east, north = WINDOW
    model = sample_gedtm(west - 0.01, south - 0.01, east + 0.01, north + 0.01, latitudes, longitudes)
    weight = np.where(np.isfinite(measured), fading_weight(distance, MEASURED_RADIUS, MODEL_RADIUS), 0)
    return np.where(weight == 1, measured, weight * np.nan_to_num(measured) + (1 - weight) * model)


def corrected_window(rows: np.ndarray, columns: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    latitudes, longitudes = 90 - rows * NODE_DEGREES, columns * NODE_DEGREES - 180
    published = read_nodes(SURFACE.output, "<i2", rows, columns)
    surface = surface_heights(published, latitudes, longitudes)
    ground = ground_heights(read_building_ground(), latitudes, longitudes)
    kept = (published <= 0) | (read_nodes(WATER, "u1", rows, columns) != LAND) | ~np.isfinite(ground)
    weight = np.where(kept, 0, city_weight(rows, columns))
    margin = 2 * regional.MAX_LEVEL_MARGIN
    if np.count_nonzero(weight) != np.count_nonzero(weight[margin:-margin, margin:-margin]):
        raise SystemExit("A área corrigida encosta na borda da janela.")
    print(f"{np.count_nonzero(weight)} pontos corrigidos de {weight.size} da janela", flush=True)
    heights = np.where(weight > 0, weight * np.nan_to_num(ground) + (1 - weight) * surface, surface)
    return heights.astype(np.float32), (weight > 0).astype(np.float32)


def rewrite_level(
    folder: Path, level: int, heights: np.ndarray, changed: np.ndarray, rows: np.ndarray, columns: np.ndarray
) -> None:
    rewritten = 0
    for x, y in window_tiles(rows, columns):
        (tile_rows, node_rows), (tile_columns, node_columns) = overlap(y, rows), overlap(x, columns)
        mask = changed[node_rows, node_columns] > 0
        if not mask.any():
            continue
        tile = read_tile(folder, "<i2", level, x, y).copy()
        tile[tile_rows, tile_columns][mask] = np.rint(heights[node_rows, node_columns][mask])
        (folder / f"{level}/{x}/{y}.bin").write_bytes(zlib.compress(tile.tobytes(), 6))
        rewritten += 1
    print(f"Nível {level}: {rewritten} blocos alterados", flush=True)


def complete_metadata(folder: Path) -> None:
    path = folder / "metadata.json"
    metadata = json.loads(path.read_text())
    metadata["source"] = f"{metadata['source']}; {GROUND_SOURCE}"
    metadata["attribution"] = f"{metadata['attribution']} {GROUND_ATTRIBUTION}"
    metadata |= {"license": GROUND_LICENSE, "data_timestamp": GROUND_TIMESTAMP}
    path.write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n")


def main() -> None:
    temporary = OUTPUT.with_name(OUTPUT.name + ".tmp")
    if temporary.exists():
        shutil.rmtree(temporary)
    rows, columns = window_nodes()
    heights, changed = corrected_window(rows, columns)
    shutil.copytree(SURFACE.output, temporary, copy_function=shutil.copyfile)
    for level in range(MAX_LEVEL, MIN_LEVEL - 1, -1):
        rewrite_level(temporary, level, heights, changed, rows, columns)
        if level > MIN_LEVEL:
            heights, changed = regional.coarsen(heights), regional.coarsen(changed)
            rows, columns = (np.arange(nodes[0] // 2 + 1, nodes[-1] // 2) for nodes in (rows, columns))
    complete_metadata(temporary)
    if OUTPUT.exists():
        shutil.rmtree(OUTPUT)
    temporary.rename(OUTPUT)
    print(f"Publicado em {OUTPUT}", flush=True)


if __name__ == "__main__":
    main()
