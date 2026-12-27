# /// script
# requires-python = ">=3.11"
# dependencies = ["duckdb>=1.4"]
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
from pathlib import Path

import duckdb
from regions import REGIONS, RELEASE, openstreetmap_path, overture_path

PLACES = f"s3://overturemaps-us-west-2/release/{RELEASE}/theme=places/type=place/*"
OVERPASS = os.environ.get("EARTH_OVERPASS", "https://overpass-api.de/api/interpreter")
CLIENT = "earth-landmarks-pipeline/1.0"
MINIMUM_FREE_BYTES = 2 * 1024**3
ATTEMPTS = 4
RETRY_SECONDS = 30
BUSY_STATUSES = (429, 502, 503, 504)


def fetch_overture(bounds: tuple[float, float, float, float], path: Path) -> None:
    west, south, east, north = bounds
    connection = duckdb.connect()
    connection.execute("INSTALL httpfs; LOAD httpfs; SET s3_region='us-west-2'; SET memory_limit='1GB'")
    connection.execute(f"""copy (
        select id, names.primary as name, basic_category as category, confidence, operating_status,
               sources[1].dataset as dataset, sources[1].license as license, brand.wikidata as brand,
               len(websites) > 0 as has_website, bbox.xmin as x, bbox.ymin as y
        from read_parquet('{PLACES}')
        where bbox.xmin between {west} and {east} and bbox.ymin between {south} and {north}
    ) to '{path.as_posix()}' (format parquet)""")


def build_query(bounds: tuple[float, float, float, float]) -> str:
    west, south, east, north = bounds
    tourism = "attraction|museum|artwork|viewpoint|zoo|aquarium|theme_park|gallery|hotel"
    amenity = (
        "hospital|school|university|college|place_of_worship|restaurant|fast_food|cafe|bar|pub|"
        "theatre|cinema|arts_centre|marketplace|pharmacy"
    )
    return f"""[out:json][timeout:300][bbox:{south},{west},{north},{east}];
(
  nwr["name"]["tourism"~"^({tourism})$"];
  nwr["name"]["historic"];
  nwr["name"]["waterway"~"^(waterfall|dam)$"];
  nwr["name"]["natural"~"^(peak|waterfall)$"];
  nwr["name"]["man_made"="lighthouse"];
  nwr["name"]["amenity"~"^({amenity})$"];
  nwr["name"]["shop"];
  nwr["name"]["leisure"~"^(park|stadium)$"];
  nwr["name"]["place"="square"];
  nwr["name"]["railway"~"^(station|halt)$"];
  nwr["name"]["landuse"="industrial"]["wikidata"];
  nwr["name"]["man_made"="works"]["wikidata"];
  way["name"]["landuse"="industrial"](if: length() > 800);
);
out tags center qt;"""


def fetch_openstreetmap(bounds: tuple[float, float, float, float], path: Path) -> None:
    request = urllib.request.Request(
        OVERPASS,
        data=urllib.parse.urlencode({"data": build_query(bounds)}).encode(),
        headers={"User-Agent": CLIENT},
    )
    for attempt in range(1, ATTEMPTS + 1):
        try:
            with urllib.request.urlopen(request, timeout=330) as response:
                content = response.read()
            break
        except urllib.error.HTTPError as error:
            if error.code not in BUSY_STATUSES or attempt == ATTEMPTS:
                raise SystemExit(f"O Overpass respondeu HTTP {error.code}. Tente mais tarde.")
            print(f"Servidor ocupado (HTTP {error.code}), nova tentativa em instantes", flush=True)
            time.sleep(RETRY_SECONDS * attempt)
    answer = json.loads(content)
    if "remark" in answer:
        raise SystemExit(f"Resposta incompleta do Overpass: {answer['remark']}")
    with gzip.open(path, "wb", 6) as target:
        target.write(content)


def download(path: Path, fetch, bounds: tuple[float, float, float, float]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(path.parent).free < MINIMUM_FREE_BYTES:
        raise SystemExit("Menos de 2 GB livres no disco. Nada foi baixado.")
    temporary = path.with_name(path.name + ".tmp")
    try:
        fetch(bounds, temporary)
        temporary.replace(path)
    finally:
        temporary.unlink(missing_ok=True)
    print(f"{path.name}: {path.stat().st_size / 1e6:.1f} MB baixados", flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa lugares conhecidos do Overture e do OpenStreetMap.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--refresh", action="store_true", help="baixa de novo mesmo que o arquivo já exista")
    options = parser.parse_args()
    jobs = ((overture_path(options.region), fetch_overture), (openstreetmap_path(options.region), fetch_openstreetmap))
    for path, fetch in jobs:
        if path.exists() and not options.refresh:
            print(f"{path.name}: já baixado. Use --refresh para atualizar.")
        else:
            download(path, fetch, REGIONS[options.region])


if __name__ == "__main__":
    main()
