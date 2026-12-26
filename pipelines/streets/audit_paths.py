import os
import sys
from pathlib import Path

PIPELINES = Path(__file__).resolve().parents[1]
CACHE = Path(os.environ.get("EARTH_AUDIT_CACHE", "/tmp/street-audit"))
DATA = CACHE / "data"
DOWNLOADS = CACHE / "downloads"

os.environ.setdefault("EARTH_DATA", str(DATA))

for folder in ("city_details", "landmarks", "streets"):
    sys.path.insert(0, str(PIPELINES / folder))

LEVEL_14 = 180 / 2**14
LEVEL_12 = 180 / 2**12
STREETS = "staging/streets/regions/recife/streets"
DETAILS = "staging/street_furniture/regions/recife/city_details"
GROUND = "staging/ground/regions/recife/terrain"
BUILDINGS = "regions/recife/buildings"
VEGETATION = "regions/recife/vegetation"
RAILWAYS = "regions/recife/railways"
RIVERS = "regions/recife/rivers/14"
WATER = "regions/recife/water/12"
TERRAIN = "regions/recife/terrain/12"
SINGLE_FILES = (
    "source/openstreetmap/recife.osm.xml.gz",
    "source/places/search/ibge_municipalities.json",
    "source/places/search/ibge_boundaries.geojson",
    f"{VEGETATION}/palms.json",
)
