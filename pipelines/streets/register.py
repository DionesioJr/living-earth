# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import json
import urllib.parse
import urllib.request
from datetime import date
from pathlib import Path

from regions import REGIONS, SOURCE

PORTAL_FILE = (
    "https://dados.recife.pe.gov.br/dataset/1702c764-ec7a-4ef0-9861-8acd0e40c819/resource/"
    "6be90377-7b6d-483c-9b58-f7f34401ee6a/download/trechos-de-logradouros.geojson"
)
OVERPASS = "https://overpass-api.de/api/interpreter"
CLIENT = "earth-streets-pipeline/1.0"


def register_path(region: str) -> Path:
    return SOURCE / f"{region}.register.geojson"


def times_path(region: str) -> Path:
    return SOURCE / f"{region}.surface_times.tsv"


def register_date(content: dict) -> date:
    stamps = [feature["properties"].get("TTRECHOSUL") for feature in content["features"]]
    latest = max(stamp for stamp in stamps if stamp)
    return date.fromisoformat(latest[:10].replace("/", "-"))


def read_times(path: Path) -> dict[int, date]:
    rows = (line.split("\t") for line in path.read_text(encoding="utf-8").splitlines() if line)
    return {int(identity): date.fromisoformat(stamp[:10]) for identity, stamp in rows}


def fetch(url: str, path: Path, data: bytes | None = None) -> None:
    request = urllib.request.Request(url, data=data, headers={"User-Agent": CLIENT})
    temporary = path.with_name(path.name + ".tmp")
    try:
        with urllib.request.urlopen(request, timeout=400) as response:
            temporary.write_bytes(response.read())
        temporary.replace(path)
    finally:
        temporary.unlink(missing_ok=True)
    print(f"{path.name}: {path.stat().st_size / 1e6:.1f} MB")


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa o cadastro de trechos e a data de cada via com piso no OSM.")
    parser.add_argument("--region", choices=("recife",), default="recife")
    region = parser.parse_args().region
    west, south, east, north = REGIONS[region]
    query = f'[out:csv(::id,::timestamp;false)][timeout:300];way["highway"]["surface"]({south},{west},{north},{east});out meta;'
    SOURCE.mkdir(parents=True, exist_ok=True)
    fetch(PORTAL_FILE, register_path(region))
    json.loads(register_path(region).read_text(encoding="utf-8"))
    fetch(OVERPASS, times_path(region), urllib.parse.urlencode({"data": query}).encode())


if __name__ == "__main__":
    main()
