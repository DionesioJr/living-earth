# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import json
import shutil
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

from regions import REGIONS, source_folder

OVERPASS = "https://overpass-api.de/api/interpreter"
CLIENT = "earth-city-details-pipeline/1.0"
MINIMUM_FREE_BYTES = 1024**3
ATTEMPTS = 4
RETRY_SECONDS = 30
BUSY_STATUSES = (429, 502, 503, 504)
PORTAL = "https://dados.recife.pe.gov.br/dataset"
CITY_FILES = {
    "recife": {
        "lighting.csv": "cb834849-e07e-43a1-a101-204b599aaebb/resource/76cb7e65-1362-4ea7-ac04-453d67e41c64/"
        "download/iluminacao-publica-do-recife-2025.csv",
        "landcover.geojson": "4eff8deb-49df-47b5-9b6b-096071f309d3/resource/74e613ac-0612-474e-b605-2ce99097c890/"
        "download/cobertura-da-terra-recife.geojson",
        "preservation_zones.geojson": "15f7cb41-d759-4b23-8ea6-eb832abd91c5/resource/"
        "01e27248-d764-405d-94bf-396d4da3b749/download/zona-especial-de-patrimonio-historico-cultural.geojson",
    }
}


def build_query(bounds: tuple[float, float, float, float]) -> str:
    west, south, east, north = bounds
    return f"""[out:json][timeout:180][bbox:{south},{west},{north},{east}];
(
  nwr["place"="square"];
  nwr["leisure"~"^(park|garden|pitch|playground)$"];
  nwr["landuse"~"^(grass|flowerbed|forest|meadow|village_green|recreation_ground|cemetery)$"];
  nwr["natural"~"^(water|wood|scrub|grassland|sand|wetland)$"];
  nwr["highway"~"^(pedestrian|footway|steps|street_lamp|traffic_signals|bus_stop)$"];
  nwr["area:highway"];
  way["highway"];
  nwr["man_made"~"^(bridge|pier|quay|flagpole|breakwater|obelisk|tower)$"];
  nwr["historic"~"^(monument|memorial)$"];
  nwr["tourism"="artwork"];
  nwr["amenity"~"^(bench|fountain)$"];
);
out body geom qt;"""


def fetch(url: str, path: Path, data: bytes | None = None) -> None:
    request = urllib.request.Request(url, data=data, headers={"User-Agent": CLIENT})
    for attempt in range(1, ATTEMPTS + 1):
        try:
            with urllib.request.urlopen(request, timeout=330) as response, path.open("wb") as target:
                shutil.copyfileobj(response, target, 1024 * 1024)
            return
        except urllib.error.HTTPError as error:
            if error.code not in BUSY_STATUSES or attempt == ATTEMPTS:
                raise SystemExit(f"O servidor respondeu HTTP {error.code}. Tente mais tarde.")
            print(f"Servidor ocupado (HTTP {error.code}), nova tentativa em instantes", flush=True)
            time.sleep(RETRY_SECONDS * attempt)


def check_openstreetmap(path: Path) -> None:
    answer = json.loads(path.read_text(encoding="utf-8"))
    if "remark" in answer:
        raise SystemExit(f"Resposta incompleta do Overpass: {answer['remark']}")


def download(path: Path, url: str, data: bytes | None, check) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(path.parent).free < MINIMUM_FREE_BYTES:
        raise SystemExit("Menos de 1 GB livre no disco. Nada foi baixado.")
    temporary = path.with_name(path.name + ".tmp")
    try:
        fetch(url, temporary, data)
        check(temporary)
        temporary.replace(path)
    finally:
        temporary.unlink(missing_ok=True)
    print(f"{path.name}: {path.stat().st_size / 1e6:.1f} MB baixados", flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa os dados do centro da cidade em detalhe.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--refresh", action="store_true", help="baixa de novo mesmo que o arquivo já exista")
    options = parser.parse_args()
    folder = source_folder(options.region)
    query = urllib.parse.urlencode({"data": build_query(REGIONS[options.region])}).encode()
    jobs = [(folder / "osm.json", OVERPASS, query, check_openstreetmap)]
    jobs += [(folder / name, f"{PORTAL}/{url}", None, lambda path: None)
             for name, url in CITY_FILES.get(options.region, {}).items()]
    for path, url, data, check in jobs:
        if path.exists() and not options.refresh:
            print(f"{path.name}: já baixado. Use --refresh para atualizar.")
        else:
            download(path, url, data, check)


if __name__ == "__main__":
    main()
