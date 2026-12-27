# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import gzip
import os
import shutil
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

from regions import REGIONS, SETTLEMENT_KINDS, STREET_CLASSES, source_path

URL = os.environ.get("EARTH_OVERPASS", "https://overpass-api.de/api/interpreter")
CLIENT = "earth-streets-pipeline/1.0"
ATTEMPTS = 4
RETRY_SECONDS = 30
BUSY_STATUSES = (429, 502, 503, 504)


def build_query(bounds: tuple[float, float, float, float]) -> str:
    west, south, east, north = bounds
    streets = "|".join(STREET_CLASSES)
    settlements = "|".join(SETTLEMENT_KINDS)
    return f"""[out:xml][timeout:300][bbox:{south},{west},{north},{east}];
way["highway"~"^({streets})$"]["area"!="yes"];
out body geom qt;
(
  nwr["place"~"^({settlements})$"]["name"];
  nwr["natural"~"^(beach|peak)$"]["name"];
  nwr["aeroway"="aerodrome"]["name"];
);
out tags center qt;"""


def fetch(query: str, path: Path) -> None:
    request = urllib.request.Request(
        URL,
        data=urllib.parse.urlencode({"data": query}).encode(),
        headers={"User-Agent": CLIENT, "Accept-Encoding": "gzip"},
    )
    with urllib.request.urlopen(request, timeout=330) as response:
        compressed = response.headers.get("Content-Encoding") == "gzip"
        body = gzip.GzipFile(fileobj=response) if compressed else response
        with gzip.open(path, "wb", 6) as target:
            shutil.copyfileobj(body, target, 1024 * 1024)


def check_complete(path: Path) -> None:
    tail = b""
    with gzip.open(path) as content:
        while chunk := content.read(1024 * 1024):
            tail = (tail + chunk)[-4096:]
    if b"<remark>" in tail or not tail.rstrip().endswith(b"</osm>"):
        raise SystemExit(f"Resposta incompleta do Overpass: {tail[-300:].decode(errors='replace')}")


def download(region: str) -> None:
    path = source_path(region)
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + ".tmp")
    try:
        for attempt in range(1, ATTEMPTS + 1):
            try:
                fetch(build_query(REGIONS[region]), temporary)
                break
            except urllib.error.HTTPError as error:
                if error.code not in BUSY_STATUSES or attempt == ATTEMPTS:
                    raise SystemExit(f"O Overpass respondeu HTTP {error.code}. Tente mais tarde.")
                print(f"Servidor ocupado (HTTP {error.code}), nova tentativa em instantes", flush=True)
                time.sleep(max(int(error.headers.get("Retry-After") or 0), RETRY_SECONDS * attempt))
        check_complete(temporary)
        temporary.replace(path)
    finally:
        temporary.unlink(missing_ok=True)
    print(f"{region}: {path.stat().st_size / 1e6:.1f} MB baixados", flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa ruas e lugares do OpenStreetMap pelo Overpass.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--refresh", action="store_true", help="baixa de novo mesmo que o arquivo já exista")
    options = parser.parse_args()
    if source_path(options.region).exists() and not options.refresh:
        print(f"{options.region}: já baixado. Use --refresh para atualizar.")
        return
    download(options.region)


if __name__ == "__main__":
    main()
