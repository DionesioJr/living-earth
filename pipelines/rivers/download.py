# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import gzip
import json
import os
import shutil
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path

from datasets import (
    DATASETS,
    NATURAL_EARTH_LAKES,
    NATURAL_EARTH_RIVERS,
    REGIONS,
    WORLD,
    natural_earth_path,
    openstreetmap_path,
)

NATURAL_EARTH_URL = "https://naciscdn.org/naturalearth/10m/physical"
OVERPASS_URL = os.environ.get("EARTH_OVERPASS", "https://overpass-api.de/api/interpreter")
CLIENT = "earth-rivers-pipeline/1.0"
ATTEMPTS = 4
RETRY_SECONDS = 30
BUSY_STATUSES = (429, 502, 503, 504)


def build_query(bounds: tuple[float, float, float, float]) -> str:
    west, south, east, north = bounds
    return f"""[out:json][timeout:300][bbox:{south},{west},{north},{east}];
(
  way["waterway"~"^(river|stream|canal|riverbank)$"];
  wr["natural"="water"];
  wr["landuse"="reservoir"];
  relation["waterway"="riverbank"];
);
out geom qt;"""


def fetch(url: str, path: Path, query: str | None = None) -> None:
    request = urllib.request.Request(
        url,
        data=urllib.parse.urlencode({"data": query}).encode() if query else None,
        headers={"User-Agent": CLIENT, "Accept-Encoding": "gzip"} if query else {"User-Agent": CLIENT},
    )
    with urllib.request.urlopen(request, timeout=330) as response:
        if not query:
            with path.open("wb") as target:
                shutil.copyfileobj(response, target, 1024 * 1024)
            return
        compressed = response.headers.get("Content-Encoding") == "gzip"
        body = gzip.GzipFile(fileobj=response) if compressed else response
        with gzip.open(path, "wb", 6) as target:
            shutil.copyfileobj(body, target, 1024 * 1024)


def check_complete(path: Path) -> None:
    if zipfile.is_zipfile(path):
        with zipfile.ZipFile(path) as archive:
            damaged = archive.testzip()
        if damaged:
            raise SystemExit(f"Arquivo corrompido no pacote baixado: {damaged}")
        return
    with gzip.open(path) as content:
        remark = json.load(content).get("remark")
    if remark:
        raise SystemExit(f"Resposta incompleta do Overpass: {remark}")


def download(url: str, path: Path, query: str | None = None) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + ".tmp")
    try:
        for attempt in range(1, ATTEMPTS + 1):
            try:
                fetch(url, temporary, query)
                break
            except urllib.error.HTTPError as error:
                if error.code not in BUSY_STATUSES or attempt == ATTEMPTS:
                    raise SystemExit(f"O servidor respondeu HTTP {error.code}. Tente mais tarde.")
                print(f"Servidor ocupado (HTTP {error.code}), nova tentativa em instantes", flush=True)
                time.sleep(max(int(error.headers.get("Retry-After") or 0), RETRY_SECONDS * attempt))
        check_complete(temporary)
        temporary.replace(path)
    finally:
        temporary.unlink(missing_ok=True)
    print(f"{path.name}: {path.stat().st_size / 1e6:.2f} MB baixados", flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa rios e lagos do Natural Earth e do OpenStreetMap.")
    parser.add_argument("--dataset", choices=DATASETS, required=True)
    parser.add_argument("--refresh", action="store_true", help="baixa de novo mesmo que o arquivo já exista")
    options = parser.parse_args()
    if options.dataset == WORLD:
        layers = NATURAL_EARTH_RIVERS + NATURAL_EARTH_LAKES
        jobs = [(f"{NATURAL_EARTH_URL}/{layer}.zip", natural_earth_path(layer), None) for layer in layers]
    else:
        query = build_query(REGIONS[options.dataset])
        jobs = [(OVERPASS_URL, openstreetmap_path(options.dataset), query)]
    for url, path, query in jobs:
        if path.exists() and not options.refresh:
            print(f"{path.name}: já baixado. Use --refresh para atualizar.")
        else:
            download(url, path, query)


if __name__ == "__main__":
    main()
