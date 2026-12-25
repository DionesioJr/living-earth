import os
from pathlib import Path

DATA = Path(os.environ.get("EARTH_DATA") or Path(__file__).resolve().parents[2] / "data")
TILES = DATA / "places"
OUTPUT = TILES / "search"
INDEX = OUTPUT / "places.bin"
METADATA = OUTPUT / "metadata.json"
SOURCE = DATA / "source/places/search"
TERRITORIES = DATA / "source/places/cldr/territories.json"
EXTRACTS = DATA / "source/openstreetmap"

GEONAMES_URL = "https://download.geonames.org/export/dump"
CITIES = SOURCE / "cities500.zip"
BRAZIL = SOURCE / "BR.zip"
STATE_CODES = SOURCE / "admin1CodesASCII.txt"
COUNTRY_INFO = SOURCE / "countryInfo.txt"

IBGE_URL = "https://servicodados.ibge.gov.br/api"
MUNICIPALITIES = SOURCE / "ibge_municipalities.json"
BOUNDARIES = SOURCE / "ibge_boundaries.geojson"

DOWNLOADS = {
    CITIES: f"{GEONAMES_URL}/{CITIES.name}",
    BRAZIL: f"{GEONAMES_URL}/{BRAZIL.name}",
    STATE_CODES: f"{GEONAMES_URL}/{STATE_CODES.name}",
    COUNTRY_INFO: f"{GEONAMES_URL}/{COUNTRY_INFO.name}",
    MUNICIPALITIES: f"{IBGE_URL}/v1/localidades/municipios",
    BOUNDARIES: f"{IBGE_URL}/v3/malhas/paises/BR?intrarregiao=municipio"
    "&formato=application/vnd.geo%2Bjson&qualidade=intermediaria",
}
