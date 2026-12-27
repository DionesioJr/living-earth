# /// script
# requires-python = ">=3.11"
# ///
import argparse
import json
import os
import time
import urllib.error
import urllib.parse
import urllib.request
import zlib

from tiles import REGIONS, source_path, write_atomically

CLIENT = "earth-lots-pipeline/1.0"
SERVER = os.environ.get("EARTH_OVERPASS", "https://overpass-api.de/api/interpreter")
BANDS = 6
ATTEMPTS = 5
SELECTORS = (
    'way["barrier"~"^(wall|fence|retaining_wall|city_wall|hedge)$"]',
    'nwr["leisure"~"^(park|pitch|playground|garden|stadium|sports_centre|golf_course|marina|swimming_pool)$"]',
    'nwr["place"="square"]',
    'nwr["highway"="pedestrian"]["area"="yes"]',
    'nwr["natural"~"^(water|wetland|beach|sand|wood|coastline)$"]',
    'way["waterway"~"^(river|stream|canal|drain|ditch)$"]',
    'nwr["waterway"="riverbank"]',
    'nwr["landuse"~"^(cemetery|grass|forest|basin|reservoir|railway|military|recreation_ground|village_green|quarry|farmland|meadow)$"]',
    'nwr["amenity"~"^(parking|school|marketplace|grave_yard|fuel|hospital|university)$"]',
    'way["railway"~"^(rail|subway|light_rail|tram)$"]',
)


def query_of(west: float, south: float, east: float, north: float) -> str:
    box = f"({south:.5f},{west:.5f},{north:.5f},{east:.5f})"
    union = "".join(f"{selector}{box};" for selector in SELECTORS)
    return f"[out:json][timeout:240][maxsize:536870912];({union});out tags geom qt;"


def fetch(query: str) -> list[dict]:
    body = urllib.parse.urlencode({"data": query}).encode()
    request = urllib.request.Request(SERVER, data=body, headers={"User-Agent": CLIENT})
    for attempt in range(ATTEMPTS):
        try:
            with urllib.request.urlopen(request, timeout=300) as response:
                answer = json.load(response)
            if "remark" in answer:
                raise SystemExit(answer["remark"])
            return answer["elements"]
        except (urllib.error.URLError, TimeoutError) as error:
            if attempt == ATTEMPTS - 1:
                raise
            print(f"nova tentativa: {error}", flush=True)
            time.sleep(20 * (attempt + 1))
    return []


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa muros, cercas e áreas abertas do OpenStreetMap.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    west, south, east, north = REGIONS[region]
    step = (north - south) / BANDS
    found = {}
    for band in range(BANDS):
        for element in fetch(query_of(west, south + band * step, east, south + (band + 1) * step)):
            found[element["type"], element["id"]] = element
        print(f"faixa {band + 1}/{BANDS}: {len(found)} elementos", flush=True)
    content = json.dumps(list(found.values()), separators=(",", ":")).encode()
    write_atomically(source_path(region), zlib.compress(content, 6))
    print(f"{region}: {source_path(region).stat().st_size / 1e6:.1f} MB gravados")


if __name__ == "__main__":
    main()
