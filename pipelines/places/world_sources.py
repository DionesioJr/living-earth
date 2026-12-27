import os
from pathlib import Path

DATA = Path(os.environ.get("EARTH_DATA") or Path(__file__).resolve().parents[2] / "data")
OUTPUT = Path(os.environ.get("EARTH_WORLD_OUTPUT") or DATA)
CURRENT_PLACES = DATA / "places"
PLACES_OUTPUT = OUTPUT / "places"
SOURCE = OUTPUT / "source/places/world"
FEATURES = SOURCE / "features.tsv.gz"

ALL_COUNTRIES_URL = "https://download.geonames.org/export/dump/allCountries.zip"

SETTLEMENT_CODES = ("PPL", "PPLA", "PPLA2", "PPLA3", "PPLA4", "PPLA5", "PPLC", "PPLG", "PPLF", "PPLL", "PPLS")
KINDS = {
    **dict.fromkeys(SETTLEMENT_CODES, "settlement"),
    "PPLX": "neighbourhood",
    **dict.fromkeys(("MT", "MTS", "PK", "PKS", "VLC"), "peak"),
    **dict.fromkeys(("ISL", "ISLS", "ATOL"), "island"),
    **dict.fromkeys(("BAY", "BAYS", "GULF"), "bay"),
    **dict.fromkeys(("PRK", "RESN", "RESW", "RESF"), "park"),
    "AIRP": "airport",
    "ADM1": "state",
}
