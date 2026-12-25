# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import gzip
import json
import time
import urllib.error
import urllib.parse
import urllib.request

from sources import OVERPASS, REGIONS, RUNWAY_TABLE, SOURCE, features_path, runway_table_path

CLIENT = {"User-Agent": "earth-airports-pipeline/1.0"}
ATTEMPTS = 5
RETRY_SECONDS = 15


def fetch(url: str, form: dict[str, str] | None = None) -> bytes:
    body = urllib.parse.urlencode(form).encode() if form else None
    for attempt in range(1, ATTEMPTS + 1):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, body, CLIENT), timeout=120) as response:
                return response.read()
        except urllib.error.HTTPError as error:
            if attempt == ATTEMPTS or error.code not in (429, 502, 503, 504):
                raise SystemExit(f"{url} respondeu HTTP {error.code}. Tente mais tarde.") from error
            print(f"Servidor ocupado (HTTP {error.code}), nova tentativa em instantes", flush=True)
            time.sleep(RETRY_SECONDS * attempt)
    raise AssertionError


def download_features(region: str) -> None:
    west, south, east, north = REGIONS[region]
    query = f'[out:json][timeout:90][bbox:{south},{west},{north},{east}];way["aeroway"];out body geom qt;'
    content = fetch(OVERPASS, {"data": query})
    answer = json.loads(content)
    if "remark" in answer:
        raise SystemExit(f"Resposta incompleta do Overpass: {answer['remark']}")
    features_path(region).write_bytes(gzip.compress(content))
    print(f"{region}: {len(answer['elements'])} elementos de {answer['osm3s']['timestamp_osm_base']}", flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa pistas e pátios do OpenStreetMap e o cadastro OurAirports.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    SOURCE.mkdir(parents=True, exist_ok=True)
    download_features(region)
    runway_table_path().write_bytes(fetch(RUNWAY_TABLE))


if __name__ == "__main__":
    main()
