import json
import os
import sys
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1]))

from city_registry import bounds_of, detail_bounds_of, detailed_cities

DATA = Path(__file__).resolve().parents[2] / "data"
REGIONS = {
    "recife": (-35.4, -8.6, -34.7, -7.5),
    "fernando_de_noronha": (-32.70, -4.05, -32.15, -3.65),
}
CRS = os.environ.get("EARTH_UTM", "EPSG:32725")
REGIONS |= {name: bounds_of(name) for name in detailed_cities()}
LEVEL = 14
TILE_DEGREES = 180 / 2**LEVEL
CBERS_SCENES = {
    "recife": ["20250120_192_123", "20241225_191_123", "20230511_192_123"],
    "fernando_de_noronha": [],
}
SENTINEL_SCENES = {
    "recife": [
        "S2B_25MBM_20250416_0_L2A",
        "S2A_25MBM_20260707_0_L2A",
        "S2A_25MBM_20240715_0_L2A",
        "S2B_25MBM_20240829_0_L2A",
        "S2A_25MBM_20250324_0_L2A",
        "S2B_25LBL_20250416_0_L2A",
        "S2A_25LBL_20250324_0_L2A",
        "S2B_25LBL_20240112_0_L2A",
    ],
    "fernando_de_noronha": [
        "S2B_25MER_20261104_0_L2A",
        "S2C_25MER_20260910_0_L2A",
        "S2C_25MER_20250217_0_L2A",
        "S2B_25MER_20250523_0_L2A",
        "S2C_25MER_20260202_0_L2A",
        "S2C_25MER_20250319_0_L2A",
    ],
}
def scenes_path(region: str) -> Path:
    return DATA / f"source/building_colors/{region}/scenes.json"


def detail_of(region: str) -> tuple:
    return detail_bounds_of(region)


for name in detailed_cities():
    found = json.loads(scenes_path(name).read_text()) if scenes_path(name).exists() else {}
    CBERS_SCENES[name] = found.get("cbers", [])
    SENTINEL_SCENES[name] = found.get("sentinel", [])


REMOTE_READING = {
    "GDAL_DISABLE_READDIR_ON_OPEN": "EMPTY_DIR",
    "GDAL_HTTP_MULTIRANGE": "SERIAL",
    "GDAL_HTTP_MAX_RETRY": "2",
    "GDAL_HTTP_RETRY_DELAY": "3",
    "GDAL_HTTP_RETRY_CODES": "ALL",
    "GDAL_HTTP_TIMEOUT": "900",
    "GDAL_HTTP_LOW_SPEED_LIMIT": "1000",
    "GDAL_HTTP_LOW_SPEED_TIME": "60",
    "GDAL_HTTP_USERAGENT": "earth-building-colors-pipeline/1.0",
    "GDAL_CACHEMAX": "256",
}
os.environ.update(REMOTE_READING)


def cbers_url(scene: str) -> str:
    date, path, row = scene.split("_")
    folder = f"{path}/{row}/{date[:4]}/{int(date[4:6])}"
    name = f"CBERS4A_WPM_PCA_RGB321_{scene}.tif"
    return f"/vsicurl/https://data.inpe.br/bdc/data/CB4A-WPM-PCA-FUSED/v001/{folder}/{name}"


def sentinel_url(scene: str, band: str) -> str:
    _, grid, date, *_ = scene.split("_")
    folder = f"{grid[:2]}/{grid[2]}/{grid[3:]}/{date[:4]}/{int(date[4:6])}/{scene}"
    return f"/vsicurl/https://sentinel-cogs.s3.us-west-2.amazonaws.com/sentinel-s2-l2a-cogs/{folder}/{band}.tif"


def buildings_path(region: str) -> Path:
    return DATA / f"regions/{region}/buildings"


def output_path(region: str) -> Path:
    return DATA / f"regions/{region}/building_colors"


def tagged_path(region: str) -> Path:
    return DATA / f"source/building_colors/{region}/overture_colors.json"
