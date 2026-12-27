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

from sources import REGIONS, TRACK_KINDS, source_path

OVERPASS = os.environ.get("EARTH_OVERPASS", "https://overpass-api.de/api/interpreter")
CLIENT = {"User-Agent": "earth-railways-pipeline/1.0"}
MINIMUM_FREE_BYTES = 1024**3
ATTEMPTS = 5
RETRY_SECONDS = 30
BUSY_STATUSES = (429, 502, 503, 504)


def build_query(bounds: tuple[float, float, float, float]) -> str:
    west, south, east, north = bounds
    kinds = "|".join(TRACK_KINDS)
    return f"""[out:json][timeout:300][maxsize:536870912][bbox:{south},{west},{north},{east}];
way["railway"~"^({kinds})$"]->.tracks;
(
  .tracks;
  nwr["railway"~"^(platform|station|halt|stop|level_crossing|crossing|tram_stop|subway_entrance|buffer_stop)$"];
  nwr["public_transport"="platform"]["train"="yes"];
  nwr["public_transport"="platform"]["subway"="yes"];
  nwr["public_transport"="station"];
  nwr["building"="train_station"];
  way(around.tracks:30)["barrier"~"^(wall|fence|retaining_wall|guard_rail|city_wall)$"];
  way(around.tracks:40)["highway"];
  way(around.tracks:5)["waterway"];
  way(around.tracks:60)["building"~"^(roof|train_station|transportation)$"];
);
out body geom qt;"""


def fetch(query: str) -> bytes:
    body = urllib.parse.urlencode({"data": query}).encode()
    for attempt in range(1, ATTEMPTS + 1):
        try:
            with urllib.request.urlopen(urllib.request.Request(OVERPASS, body, CLIENT), timeout=330) as response:
                return response.read()
        except urllib.error.HTTPError as error:
            if attempt == ATTEMPTS or error.code not in BUSY_STATUSES:
                raise SystemExit(f"O Overpass respondeu HTTP {error.code}. Tente mais tarde.") from error
            print(f"Servidor ocupado (HTTP {error.code}), nova tentativa em instantes", flush=True)
            time.sleep(RETRY_SECONDS * attempt)
    raise AssertionError


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa trilhos, estações, plataformas e muros do OpenStreetMap.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--refresh", action="store_true", help="baixa de novo mesmo que o arquivo já exista")
    options = parser.parse_args()
    path = source_path(options.region)
    if path.exists() and not options.refresh:
        print(f"{options.region}: já baixado. Use --refresh para atualizar.")
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(path.parent).free < MINIMUM_FREE_BYTES:
        raise SystemExit("Menos de 1 GB livre no disco. Nada foi baixado.")
    content = fetch(build_query(REGIONS[options.region]))
    answer = json.loads(content)
    if "remark" in answer:
        raise SystemExit(f"Resposta incompleta do Overpass: {answer['remark']}")
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_bytes(gzip.compress(content))
    temporary.replace(path)
    print(f"{options.region}: {len(answer['elements'])} elementos de {answer['osm3s']['timestamp_osm_base']}", flush=True)


if __name__ == "__main__":
    main()
