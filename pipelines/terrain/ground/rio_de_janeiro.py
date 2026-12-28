# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "scipy>=1.14"]
# ///
import math
import sys
from pathlib import Path

import numpy as np
from scipy.interpolate import LinearNDInterpolator
from scipy.spatial import cKDTree

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "regional"))
sys.path.append(str(Path(__file__).resolve().parent))

import build as regional
from ground_sources import GEDTM, read_gedtm
from inland import METERS_PER_DEGREE, block_of, dry_nodes
from regions import DATA, REGIONS
from sources import sample

CITY = "rio_de_janeiro"
SURVEY = DATA / f"source/buildings/{CITY}/survey.npy"
MEASURED_RADIUS, MODEL_RADIUS = 30.0, 120.0
EDGE_FADE_M = 900.0
THIN_M = 12.0
BLOCK_NODES = 512
BLOCK_MARGIN_M = 600.0
BASE_RANGE = (-3.0, 1100.0)


def survey_points(scale: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    rows = np.load(SURVEY)
    base = rows["base"]
    kept = np.isfinite(base) & (base > BASE_RANGE[0]) & (base < BASE_RANGE[1])
    positions = np.column_stack((rows["x"][kept] / 1e7, rows["y"][kept] / 1e7)) * scale
    cells = np.floor(positions / THIN_M).astype(np.int64)
    _, first = np.unique(cells[:, 0] * 10_000_000 + cells[:, 1], return_index=True)
    return positions[first], base[kept][first]


def edge_weight(region, latitudes: np.ndarray, longitudes: np.ndarray) -> np.ndarray:
    west, south, east, north = block_of(region.bounds)
    height = np.minimum(north - latitudes, latitudes - south) * METERS_PER_DEGREE
    width = np.minimum(longitudes - west, east - longitudes) * METERS_PER_DEGREE * math.cos(math.radians(-23.0))
    inside = np.minimum(height[:, None], width[None, :])
    return np.clip(inside / EDGE_FADE_M, 0, 1).astype(np.float32)


def bare_ground(region, grid: np.ndarray, latitudes: np.ndarray, longitudes: np.ndarray) -> dict:
    heights, transform = read_gedtm(
        longitudes[0] - 0.01, latitudes[-1] - 0.01, longitudes[-1] + 0.01, latitudes[0] + 0.01
    )
    model_grid = heights.astype(np.float32)
    columns = (longitudes - transform.c) / transform.a - 0.5
    scale = np.array([math.cos(math.radians(-22.9)), 1.0]) * METERS_PER_DEGREE
    points, base = survey_points(scale)
    tree = cKDTree(points)
    dry = dry_nodes(region, latitudes, longitudes)
    edge = edge_weight(region, latitudes, longitudes)
    measured_nodes = model_nodes = 0
    offsets = []
    for top in range(0, latitudes.size, BLOCK_NODES):
        band = np.s_[top : top + BLOCK_NODES]
        model = sample(model_grid, (latitudes[band] - transform.f) / transform.e - 0.5, columns)
        share = np.where(dry[band] & np.isfinite(model), edge[band], 0)
        ground = grid[band] * (1 - share) + np.nan_to_num(model) * share
        model_nodes += int((share > 0).sum())
        for left in range(0, longitudes.size, BLOCK_NODES):
            span = np.s_[left : left + BLOCK_NODES]
            nodes = np.stack(np.meshgrid(longitudes[span], latitudes[band]), axis=-1) * scale
            flat = nodes.reshape(-1, 2)
            distance = tree.query(flat, distance_upper_bound=MODEL_RADIUS, workers=2)[0]
            near = np.nonzero((distance < MODEL_RADIUS) & dry[band][:, span].ravel())[0]
            if not near.size:
                continue
            low, high = flat.min(axis=0) - BLOCK_MARGIN_M, flat.max(axis=0) + BLOCK_MARGIN_M
            own = np.all((points >= low) & (points <= high), axis=1)
            if own.sum() < 4:
                continue
            measured = LinearNDInterpolator(points[own], base[own])(flat[near])
            found = np.isfinite(measured)
            near, measured = near[found], measured[found]
            weight = np.clip((MODEL_RADIUS - distance[near]) / (MODEL_RADIUS - MEASURED_RADIUS), 0, 1)
            block = ground[:, span]
            values = block.ravel()
            offsets.append(float(np.median(measured - values[near])) if near.size else 0.0)
            values[near] = values[near] * (1 - weight) + measured * weight
            ground[:, span] = values.reshape(block.shape)
            measured_nodes += near.size
        grid[band] = ground
        print(f"linha {top} de {latitudes.size}", flush=True)
    print(f"{CITY}: {measured_nodes} nós medidos, {model_nodes} nós com GEDTM30, "
          f"diferença mediana medido menos modelo {np.median(offsets):.2f} m", flush=True)
    return {
        "source": (
            "inside the municipality of Rio de Janeiro, ground height (base field) of the buildings of the LiDAR "
            "survey Edificacoes 2019, Instituto Pereira Passos, interpolated between buildings; more than 120 m from "
            "any building, GEDTM30 v1.2 (" + GEDTM.rsplit("/", 1)[-1] + "), a modelled estimate of the bare ground, "
            "not a survey; water keeps Copernicus"
        ),
        "attribution": (
            "Instituto Pereira Passos, Prefeitura da Cidade do Rio de Janeiro, Edificações 2019 (CC BY 4.0). "
            "GEDTM30, OpenLandMap / OpenGeoHub, doi: 10.7717/peerj.19673 (CC BY 4.0)."
        ),
        "license": "CC-BY-4.0 (IPP, GEDTM30), Copernicus DEM licence (GLO-30), GEBCO public domain",
        "data_timestamp": "IPP LiDAR 2019; GEDTM30 v1.2 for 2006-2015; Copernicus GLO-30 2011-2015",
    }


if __name__ == "__main__":
    regional.bare_ground = bare_ground
    regional.build(REGIONS[CITY])
