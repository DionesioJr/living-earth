# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "scipy>=1.14", "shapely>=2.1"]
# ///
import json
import os
import sys
import time
import urllib.parse
import urllib.request
import zlib
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path

import numpy
import shapely

import download
import build

CITY = "rio_de_janeiro"
NEAR_COAST_DEGREES = 250 / 111_000
BOUNDS = (-43.75, -23.08, -43.0, -22.75)
SCENES = [
    ("S2A_23KPQ_20240830_0_L2A", "S2A_23KQQ_20240830_0_L2A"),
    ("S2A_23KPQ_20250916_0_L2A", "S2A_23KQQ_20250916_1_L2A"),
    ("S2B_23KPQ_20240815_0_L2A", "S2B_23KQQ_20240815_0_L2A"),
    ("S2B_23KPQ_20260904_0_L2A", "S2B_23KQQ_20260904_0_L2A"),
    ("S2C_23KPQ_20250626_0_L2A", "S2C_23KQQ_20250626_0_L2A"),
    ("S2C_23KPQ_20251223_0_L2A", "S2C_23KQQ_20251223_0_L2A"),
]
PLACES = {
    "Praia de Copacabana, areia": (-22.9716, -43.1828, True),
    "Praia de Ipanema, areia": (-22.9866, -43.2040, True),
    "Aeroporto Santos Dumont": (-22.9105, -43.1631, False),
    "Centro, Cinelândia": (-22.9100, -43.1758, False),
}


def fetch(url: str, query: str) -> dict:
    request = urllib.request.Request(url, urllib.parse.urlencode({"data": query}).encode(), {"User-Agent": download.CLIENT})
    with urllib.request.urlopen(request, timeout=240) as response:
        answer = json.load(response)
    if "remark" in answer:
        raise OSError(answer["remark"])
    return answer


def local_elements(coast: list) -> list:
    lines = [shapely.LineString([(p["lon"], p["lat"]) for p in way["geometry"]])
             for way in coast if way.get("tags", {}).get("natural") == "coastline" and len(way.get("geometry", [])) > 1]
    reach = shapely.STRtree(lines)
    found = []
    for dataset, field, tag in (("buildings", "rings", "building"), ("streets", "points", "highway")):
        for path in (download.DATA / "regions" / CITY / dataset).glob("*/*.bin"):
            items = json.loads(zlib.decompress(path.read_bytes()))[dataset]
            if tag == "highway":
                items = [item for item in items if item["class"] not in ("path", "track")]
            if not items:
                continue
            points = [item[field][0] if tag == "highway" else item[field][0][0] for item in items]
            near = reach.query(shapely.points(numpy.array(points)), predicate="dwithin", distance=NEAR_COAST_DEGREES)
            for index in numpy.unique(near[0]):
                line = items[index][field] if tag == "highway" else items[index][field][0]
                if tag == "building":
                    line = line + line[:1]
                found.append({"type": "way", "id": -len(found) - 1, "tags": {tag: "yes"},
                              "geometry": [{"lon": x, "lat": y} for x, y in line]})
    return found


def tiled_download() -> None:
    servers = ("https://overpass.private.coffee/api/interpreter",
               "https://maps.mail.ru/osm/tools/overpass/api/interpreter")
    west, south, east, north = BOUNDS
    columns, rows = 6, 3
    deadline = time.monotonic() + 540
    queries = dict(download.QUERIES)
    queries["openstreetmap_not_sand"] = tuple(
        item for item in queries["openstreetmap_not_sand"] if "around.coast" not in item
    ) + ('way["natural"="coastline"]',)
    for kind, selectors in queries.items():
        path = download.openstreetmap_path(CITY, kind)
        if path.exists():
            continue
        found, stamp = {}, None
        for number in range(columns * rows):
            part = path.with_name(f"part_{kind}_{number}.json")
            if not part.exists():
                left = west + (east - west) / columns * (number % columns)
                bottom = south + (north - south) / rows * (number // columns)
                box = f"{bottom},{left},{bottom + (north - south) / rows},{left + (east - west) / columns}"
                query = (f'[out:json][timeout:120][bbox:{box}];way["natural"="coastline"]->.coast;'
                         f'({"".join(item + ";" for item in selectors)});out geom;')
                for attempt in range(4):
                    if time.monotonic() > deadline:
                        print("Faltam partes. Rode de novo.", flush=True)
                        raise SystemExit(3)
                    try:
                        answer = fetch(servers[attempt % 2], query)
                        break
                    except (OSError, ValueError) as problem:
                        print(problem, flush=True)
                        time.sleep(10)
                else:
                    print("Faltam partes. Rode de novo.", flush=True)
                    raise SystemExit(3)
                part.parent.mkdir(parents=True, exist_ok=True)
                part.write_text(json.dumps(answer))
                print(f"{kind}: parte {number + 1} de {columns * rows}", flush=True)
            answer = json.loads(part.read_text())
            stamp = stamp or answer["osm3s"]
            found |= {(element["type"], element["id"]): element for element in answer["elements"]}
        elements = list(found.values())
        if kind == "openstreetmap_not_sand":
            elements += local_elements(elements)
        path.write_text(json.dumps({"osm3s": stamp, "elements": elements}))
        for part in path.parent.glob(f"part_{kind}_*.json"):
            part.unlink()
        print(f"{kind}: {len(found)} elementos", flush=True)


def sand_check():
    specification = spec_from_file_location("sand_verify", Path(__file__).with_name("verify.py"))
    module = module_from_spec(specification)
    specification.loader.exec_module(module)
    return module


def main() -> None:
    verify = sand_check()
    build.REGIONS[CITY] |= {"scenes": SCENES, "reference": ()}
    download.BOUNDS[CITY] = BOUNDS
    download.OVERPASS_URL = os.environ.get("EARTH_OVERPASS", download.OVERPASS_URL)
    verify.PLACES[CITY] = PLACES
    step = sys.argv.pop(1)
    if step == "download":
        tiled_download()
        return
    sys.argv.append(CITY)
    {"build": build.main, "verify": verify.main}[step]()


if __name__ == "__main__":
    main()
