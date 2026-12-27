# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import json
import os
import shutil
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

from regions import REGIONS, source_folder

OVERPASS = os.environ.get("EARTH_OVERPASS", "https://overpass-api.de/api/interpreter")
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
        "squares.geojson": "b3a3a033-3611-485c-8d18-d02c5a42563d/resource/054f05a9-a113-47e0-a46f-720e4828eaf2/"
        "download/parques-e-pracas.geojson",
        "listed_trees.geojson": "42bbfbf1-57ad-4121-9087-ac52d0511a3a/resource/1104dfc8-5afb-467c-9135-f83257249c15/"
        "download/arvores-tombadas-georreferenciadas.geojson",
        "gyms_city.csv": "807bd4a4-aba8-413e-8f6a-abfce82eaba3/resource/07a588bf-c199-474e-8f51-cf18cb46b708/"
        "download/academia-da-cidade.csv",
        "gyms_recife.csv": "0119c2c6-60c0-4b41-86ff-2fd419dc9c91/resource/db9cfac3-a78b-43d5-9f5e-0fb26220364e/"
        "download/academias-recife.csv",
        "bike_racks.geojson": "c2b09099-ae9b-4985-8c4b-dc5b14ba6545/resource/a290b35f-0f2f-440a-a437-ad478a9076ff/"
        "download/paraciclos-implantados-no-recife.geojson",
        "recycling_points.csv": "b666164e-b813-4ab7-9842-f3bbdcdda07e/resource/bab62397-be40-436a-bc9c-fe7c7bacc0c6/"
        "download/pontos-de-coleta.csv",
        "traffic_cameras.csv": "9acffb30-ed06-4b16-84ff-710478f18760/resource/36c2b47b-f439-4895-8b65-3f3dda36a4a7/"
        "download/lista-de-equipamentos-de-fiscalizacao-de-transito.csv",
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


def build_centre_query(bounds: tuple[float, float, float, float]) -> str:
    west, south, east, north = bounds
    return f"""[out:json][timeout:120][bbox:{south},{west},{north},{east}];
(
  way["railway"="disused"];
  node["barrier"="block"];
  way(371960112);
);
out body geom qt;"""


def scoped(query: str, region: str) -> str:
    if region == "recife":
        return query
    west, south, east, north = REGIONS[region]
    header = 'area["boundary"="administrative"]["admin_level"="8"]["name"="Recife"]->.city;'
    return query.replace(header, "").replace("(area.city)", f"({south},{west},{north},{east})")


def build_squares_query() -> str:
    return """[out:json][timeout:300][maxsize:536870912];
area["boundary"="administrative"]["admin_level"="8"]["name"="Recife"]->.city;
(
  nwr["leisure"~"^(park|garden|playground|pitch|fitness_station|bandstand|track|swimming_pool)$"](area.city);
  nwr["place"="square"](area.city);
  nwr["amenity"~"^(fountain|bench|waste_basket|shelter)$"](area.city);
  nwr["natural"~"^(water|sand|wood|scrub|grassland)$"](area.city);
  nwr["landuse"~"^(grass|flowerbed|recreation_ground|village_green|meadow)$"](area.city);
  way["highway"~"^(footway|path|pedestrian|steps|cycleway|track)$"](area.city);
  nwr["historic"](area.city);
  nwr["tourism"="artwork"](area.city);
  nwr["barrier"](area.city);
  nwr["man_made"~"^(flagpole|obelisk|gazebo|pier)$"](area.city);
  nwr["building"="bandstand"](area.city);
);
out body geom qt;"""


def build_furniture_query() -> str:
    return """[out:json][timeout:300][maxsize:536870912];
area["boundary"="administrative"]["admin_level"="8"]["name"="Recife"]->.city;
(
  node["highway"~"^(crossing|stop|give_way|traffic_signals|street_lamp|bus_stop)$"](area.city);
  node["traffic_sign"](area.city);
  nwr["amenity"~"^(waste_basket|recycling|post_box|bicycle_parking)$"](area.city);
  node["barrier"~"^(bollard|gate)$"](area.city);
  node["entrance"](area.city);
  node["emergency"="fire_hydrant"](area.city);
);
out body center qt;"""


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
    parser = argparse.ArgumentParser(description="Baixa os dados do centro e das praças da cidade em detalhe.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--refresh", action="store_true", help="baixa de novo mesmo que o arquivo já exista")
    options = parser.parse_args()
    folder = source_folder(options.region)
    query = urllib.parse.urlencode({"data": build_query(REGIONS[options.region])}).encode()
    squares_query = urllib.parse.urlencode({"data": scoped(build_squares_query(), options.region)}).encode()
    furniture_query = urllib.parse.urlencode({"data": scoped(build_furniture_query(), options.region)}).encode()
    centre_query = urllib.parse.urlencode({"data": build_centre_query(REGIONS[options.region])}).encode()
    jobs = [(folder / "osm.json", OVERPASS, query, check_openstreetmap),
            (folder / "osm_centre.json", OVERPASS, centre_query, check_openstreetmap),
            (folder / "osm_furniture.json", OVERPASS, furniture_query, check_openstreetmap),
            (folder / "osm_squares.json", OVERPASS, squares_query, check_openstreetmap)]
    jobs += [(folder / name, f"{PORTAL}/{url}", None, lambda path: None)
             for name, url in CITY_FILES.get(options.region, {}).items()]
    for path, url, data, check in jobs:
        if path.exists() and not options.refresh:
            print(f"{path.name}: já baixado. Use --refresh para atualizar.")
        else:
            download(path, url, data, check)


if __name__ == "__main__":
    main()
