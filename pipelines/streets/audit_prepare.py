# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import math
import shutil
import sys
import time
import urllib.parse
from pathlib import Path

import audit_paths
from audit_paths import DATA, DOWNLOADS

sys.path.insert(0, str(audit_paths.PIPELINES / "city_details"))

from download import OVERPASS, PORTAL, check_openstreetmap, download

CENTRE = (-34.87107, -8.06318)
REACH_M = 21_500
CITY_SEGMENTS = (
    f"{PORTAL}/1702c764-ec7a-4ef0-9861-8acd0e40c819/resource/6be90377-7b6d-483c-9b58-f7f34401ee6a/"
    "download/trechos-de-logradouros.geojson"
)
POINTS_QUERY = """[out:json][timeout:300][maxsize:536870912];
(
node["highway"~"^(crossing|stop|give_way|traffic_signals|street_lamp|bus_stop)$"](around:20500,{lat},{lon});
node["traffic_sign"](around:20500,{lat},{lon});
node["amenity"~"^(waste_basket|waste_disposal)$"](around:20500,{lat},{lon});
node["railway"="level_crossing"](around:20500,{lat},{lon});
);
out body qt;
way["footway"="sidewalk"](around:20500,{lat},{lon});
out geom qt;"""


def fetch_sources() -> None:
    query = urllib.parse.urlencode({"data": POINTS_QUERY.format(lat=CENTRE[1], lon=CENTRE[0])}).encode()
    jobs = [(DOWNLOADS / "osm_points.json", OVERPASS, query, check_openstreetmap),
            (DOWNLOADS / "city_segments.geojson", CITY_SEGMENTS, None, lambda path: None)]
    for path, url, data, check in jobs:
        if path.exists():
            print(f"{path.name}: já baixado.")
        else:
            download(path, url, data, check)


def tile_window(level: int) -> tuple[range, range]:
    size = 180 / 2**level
    latitude = REACH_M / 110_574
    longitude = REACH_M / (111_320 * math.cos(math.radians(CENTRE[1])))
    west, east = CENTRE[0] - longitude, CENTRE[0] + longitude
    south, north = CENTRE[1] - latitude, CENTRE[1] + latitude
    return (range(math.floor((west + 180) / size), math.floor((east + 180) / size) + 1),
            range(math.floor((90 - north) / size), math.floor((90 - south) / size) + 1))


def copy(source: Path, target: Path) -> int:
    if not source.exists() or target.exists():
        return 0
    target.parent.mkdir(parents=True, exist_ok=True)
    temporary = target.with_name(target.name + ".tmp")
    shutil.copyfile(source, temporary)
    temporary.replace(target)
    return target.stat().st_size


def copy_data(repository: Path) -> None:
    layers = {14: (audit_paths.STREETS, audit_paths.DETAILS, audit_paths.BUILDINGS, audit_paths.VEGETATION,
                   audit_paths.RAILWAYS, audit_paths.RIVERS),
              12: (audit_paths.WATER, audit_paths.TERRAIN, f"{audit_paths.GROUND}/12")}
    size = sum(copy(repository / name, DATA / name) for name in audit_paths.SINGLE_FILES)
    for level, folders in layers.items():
        columns, rows = tile_window(level)
        for folder in folders:
            for x in columns:
                for y in rows:
                    size += copy(repository / folder / str(x) / f"{y}.bin", DATA / folder / str(x) / f"{y}.bin")
    print(f"{size / 1e6:.0f} MB copiados para {DATA}")


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa os dados abertos e copia os blocos usados na auditoria.")
    parser.add_argument("--repository", type=Path, required=True, help="pasta data do jogo (somente leitura)")
    repository = parser.parse_args().repository
    started = time.monotonic()
    fetch_sources()
    copy_data(repository)
    print(f"{time.monotonic() - started:.0f} s")


if __name__ == "__main__":
    main()
