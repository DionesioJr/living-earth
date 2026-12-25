from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "data/source/stars"
OUTPUT = ROOT / "data/stars"

CATALOG = SOURCE / "hyg_v44.csv.gz"
CATALOG_URL = "https://codeberg.org/astronexus/hyg/media/branch/main/data/hyg/CURRENT/hyg_v44.csv.gz"
CATALOG_SHA256 = "00b349893b9a53106dd488d8371e8d2fa586043e500bb3cdb8bff3931682197d"
CATALOG_DATE = "2026-07-12"

FAINTEST_MAGNITUDE = 6.5
MISSING_COLOR = -32768
RECORD = "<iiiihh"
METADATA = {
    "source": "HYG 4.4 star database (Hipparcos, Yale Bright Star and Gliese catalogs)",
    "attribution": "HYG Database v4.4, David Nash (astronexus), CC BY-SA 4.0",
    "license": "CC-BY-SA-4.0",
    "source_url": "https://codeberg.org/astronexus/hyg",
    "data_timestamp": CATALOG_DATE,
}
