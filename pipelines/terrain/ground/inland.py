import math
import sys
from pathlib import Path

import numpy as np
import rasterio
from scipy.ndimage import distance_transform_edt

sys.path.append(str(Path(__file__).resolve().parents[2]))

from city_registry import detailed_cities
from ground_sources import GEDTM, read_gedtm
from sources import CELL_PIXELS, COPERNICUS, sample

METERS_PER_DEGREE = 111_320
BLOCK_LEVEL = 8
EDGE_FADE_M = 900.0
BAND_NODES = 512
NO_WATER = 0


def block_of(bounds: tuple) -> tuple[float, float, float, float]:
    west, south, east, north = bounds
    size = 180 / 2**BLOCK_LEVEL
    return (
        math.floor((west + 180) / size) * size - 180,
        90 - math.ceil((90 - south) / size) * size,
        math.ceil((east + 180) / size) * size - 180,
        90 - math.floor((90 - north) / size) * size,
    )


def edge_weight(latitudes: np.ndarray, longitudes: np.ndarray) -> np.ndarray:
    covered = np.zeros((latitudes.size, longitudes.size), bool)
    for city in detailed_cities().values():
        west, south, east, north = block_of(city["bounds"])
        rows = np.nonzero((latitudes <= north) & (latitudes >= south))[0]
        columns = np.nonzero((longitudes >= west) & (longitudes <= east))[0]
        if rows.size and columns.size:
            covered[rows[0] : rows[-1] + 1, columns[0] : columns[-1] + 1] = True
    spacing = abs(float(latitudes[1] - latitudes[0])) * METERS_PER_DEGREE
    scale = math.cos(math.radians(float(latitudes.mean())))
    inside = distance_transform_edt(covered, sampling=(spacing, spacing * scale))
    return np.clip(inside / EDGE_FADE_M, 0, 1).astype(np.float32)


def dry_nodes(region, latitudes: np.ndarray, longitudes: np.ndarray) -> np.ndarray:
    dry = np.zeros((latitudes.size, longitudes.size), bool)
    for row in range(region.cell_rows):
        for column in range(region.cell_columns):
            north, west = region.north - row, region.west + column
            rows = np.nonzero((latitudes <= north) & (latitudes > north - 1))[0]
            columns = np.nonzero((longitudes >= west) & (longitudes < west + 1))[0]
            if not (rows.size and columns.size):
                continue
            with rasterio.open(COPERNICUS / f"Copernicus_DSM_COG_10_{region.cell(row, column)}_WBM.tif") as dataset:
                water = dataset.read(1)
            source_rows = np.minimum(np.rint((north - latitudes[rows]) * CELL_PIXELS).astype(int), CELL_PIXELS - 1)
            source_columns = np.minimum(np.rint((longitudes[columns] - west) * CELL_PIXELS).astype(int), CELL_PIXELS - 1)
            dry[np.ix_(rows, columns)] = water[np.ix_(source_rows, source_columns)] == NO_WATER
    return dry


def bare_ground(region, grid: np.ndarray, latitudes: np.ndarray, longitudes: np.ndarray) -> dict:
    name = region.output.parent.name
    if name not in detailed_cities():
        return {}
    heights, transform = read_gedtm(
        longitudes[0] - 0.01, latitudes[-1] - 0.01, longitudes[-1] + 0.01, latitudes[0] + 0.01
    )
    ground = heights.astype(np.float32)
    weight = np.where(dry_nodes(region, latitudes, longitudes), edge_weight(latitudes, longitudes), 0).astype(np.float32)
    columns = (longitudes - transform.c) / transform.a - 0.5
    for start in range(0, latitudes.size, BAND_NODES):
        band = np.s_[start : start + BAND_NODES]
        model = sample(ground, (latitudes[band] - transform.f) / transform.e - 0.5, columns)
        share = np.where(np.isfinite(model), weight[band], 0)
        grid[band] = grid[band] * (1 - share) + np.nan_to_num(model) * share
    print(f"{name}: chão sem os prédios aplicado a {int((weight > 0).sum())} pontos", flush=True)
    return {
        "source": (
            "land heights from GEDTM30 v1.2 (" + GEDTM.rsplit("/", 1)[-1] + "), a modelled estimate of the bare "
            "ground, not a survey; water keeps Copernicus; blended with Copernicus over 900 m at the outer edges of "
            "the terrain tiles of the city"
        ),
        "attribution": "GEDTM30, OpenLandMap / OpenGeoHub, doi: 10.7717/peerj.19673 (CC BY 4.0).",
        "license": "Copernicus DEM licence (GLO-30), CC-BY-4.0 (GEDTM30), GEBCO public domain",
        "data_timestamp": "Copernicus GLO-30 2011-2015; GEDTM30 v1.2 for 2006-2015",
    }
