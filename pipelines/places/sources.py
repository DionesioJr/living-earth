import os
from pathlib import Path

DATA = Path(os.environ.get("EARTH_DATA") or Path(__file__).resolve().parents[2] / "data")
SOURCE = DATA / "source/places"
OUTPUT = DATA / "places"

NATURAL_EARTH_URL = "https://naciscdn.org/naturalearth/10m"
NATURAL_EARTH_LAYERS = {
    "ne_10m_populated_places": "cultural",
    "ne_10m_admin_0_countries": "cultural",
    "ne_10m_admin_1_states_provinces": "cultural",
    "ne_10m_geography_marine_polys": "physical",
    "ne_10m_geography_regions_polys": "physical",
    "ne_10m_geography_regions_points": "physical",
    "ne_10m_geography_regions_elevation_points": "physical",
}

GEONAMES_URL = "https://download.geonames.org/export/dump"
CITIES = SOURCE / "geonames/cities5000.zip"
ALTERNATE_NAMES = SOURCE / "geonames/alternate_names.tsv.gz"

CLDR_VERSION = "49.1.0"
CLDR_TERRITORIES_URL = (
    f"https://raw.githubusercontent.com/unicode-org/cldr-json/{CLDR_VERSION}/cldr-json"
    "/cldr-localenames-full/main/pt/territories.json"
)
CLDR_ZONES_URL = (
    f"https://raw.githubusercontent.com/unicode-org/cldr-json/{CLDR_VERSION}/cldr-json"
    "/cldr-dates-full/main/pt/timeZoneNames.json"
)
CLDR_TERRITORIES = SOURCE / "cldr/territories.json"
CLDR_ZONES = SOURCE / "cldr/time_zone_names.json"

WIKIDATA_URL = "https://query.wikidata.org/sparql"
WIKIDATA_LABELS = SOURCE / "wikidata/labels.json.gz"


def natural_earth_path(layer: str) -> Path:
    return SOURCE / f"natural_earth/{layer}.zip"
