# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import json
import urllib.parse
import urllib.request
from pathlib import Path

DATA = Path(__file__).resolve().parents[2] / "data"
SOURCE = DATA / "source/ground_cover"
OVERPASS_URL = "https://overpass-api.de/api/interpreter"
CLIENT = "earth-ground-cover-pipeline/1.0"
BOUNDS = {
    "recife": (-35.3, -8.6, -34.7, -7.5),
    "fernando_de_noronha": (-32.5, -3.9, -32.36, -3.79),
}


QUERIES = {
    "openstreetmap": ('nwr["natural"="beach"]', 'nwr["natural"="sand"]'),
    "openstreetmap_not_sand": (
        'wr["landuse"~"^(industrial|port|harbour|construction)$"]',
        'wr["industrial"="port"]',
        'nwr["man_made"~"^(pier|quay|breakwater|groyne)$"]',
        'wr["natural"="bare_rock"]',
        'nwr["place"="square"](around.coast:250)',
        'way["highway"]["highway"!~"^(path|footway|steps|track)$"](around.coast:250)',
        'wr["building"](around.coast:250)',
    ),
}


def openstreetmap_path(name: str, kind: str = "openstreetmap") -> Path:
    return SOURCE / f"{kind}_{name}.json"


def download(name: str, kind: str) -> None:
    path = openstreetmap_path(name, kind)
    if path.exists():
        print(f"Já baixado: {path}")
        return
    west, south, east, north = BOUNDS[name]
    selected = "".join(f"{part};" for part in QUERIES[kind])
    query = f'[out:json][timeout:180][bbox:{south},{west},{north},{east}];way["natural"="coastline"]->.coast;({selected});out geom;'
    request = urllib.request.Request(OVERPASS_URL, urllib.parse.urlencode({"data": query}).encode(), {"User-Agent": CLIENT})
    with urllib.request.urlopen(request, timeout=240) as response:
        content = response.read()
    if "remark" in json.loads(content):
        raise SystemExit("Resposta incompleta do Overpass.")
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_bytes(content)
    temporary.replace(path)
    print(f"Baixado: {path}")


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa as praias e areias do OpenStreetMap.")
    parser.add_argument("regions", nargs="*", default=list(BOUNDS))
    for name in parser.parse_args().regions:
        for kind in QUERIES:
            download(name, kind)


if __name__ == "__main__":
    main()
