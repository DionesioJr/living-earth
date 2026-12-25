import json
import os
import sys
import urllib.request
import zipfile
from pathlib import Path

import numpy as np
import rasterio
from rasterio.windows import from_bounds

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "regional"))

from regions import DATA
from sources import sample

os.environ.setdefault("GDAL_DISABLE_READDIR_ON_OPEN", "EMPTY_DIR")
os.environ.setdefault("GDAL_HTTP_TIMEOUT", "60")

BUILDINGS = DATA / "source/buildings/recife/edificacoes-3d.zip"
BUILDINGS_MEMBER = "Edificacoes 3D.geojson"
CITY_LIMITS = (
    "https://dados.recife.pe.gov.br/dataset/ce23d3f4-7474-44d3-b310-19f3afcebf4a/resource/"
    "d5f956ce-7e1f-4c74-839b-06cb490c3721/download/limites-dos-bairros-2023.geojson"
)
GEDTM = (
    "https://s3.opengeohub.org/global/dtm/v1.2/gedtm_rf_m_30m_s_20060101_20151231_go_epsg.4326.3855_v1.2.tif"
)
GROUND_RANGE = (-2, 130)


def read_building_ground() -> np.ndarray:
    points = []
    with zipfile.ZipFile(BUILDINGS) as contents, contents.open(BUILDINGS_MEMBER) as lines:
        for line in lines:
            if not line.startswith(b'{ "type": "Feature"'):
                continue
            feature = json.loads(line.rstrip().rstrip(b",").decode("latin-1"))
            ring = np.array(feature["geometry"]["coordinates"][0][0])[:-1]
            points.append((*ring[:, :2].mean(axis=0), feature["properties"]["MDT"]))
    ground = np.array(points)
    low, high = GROUND_RANGE
    if not ((ground[:, 2] > low) & (ground[:, 2] < high)).all():
        raise SystemExit("Há cota de terreno fora do intervalo esperado no Edificações 3D.")
    return ground


def read_city_limits() -> list[dict]:
    with urllib.request.urlopen(CITY_LIMITS, timeout=60) as response:
        return [feature["geometry"] for feature in json.load(response)["features"]]


def read_gedtm(west: float, south: float, east: float, north: float) -> tuple[np.ndarray, rasterio.Affine]:
    with rasterio.open(f"/vsicurl/{GEDTM}") as dataset:
        window = from_bounds(west, south, east, north, dataset.transform).round_offsets().round_lengths()
        heights = dataset.read(1, window=window)
        heights[heights == np.float32(dataset.nodata)] = np.nan
        return heights, dataset.window_transform(window)


def sample_gedtm(west: float, south: float, east: float, north: float, latitudes: np.ndarray, longitudes: np.ndarray):
    heights, transform = read_gedtm(west, south, east, north)
    rows = (latitudes - transform.f) / transform.e - 0.5
    columns = (longitudes - transform.c) / transform.a - 0.5
    return sample(heights, rows, columns)
