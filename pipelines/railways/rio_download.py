# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import gzip
import json
import time

from download import build_query, fetch
from sources import REGIONS, source_path

CITY = "rio_de_janeiro"
COLUMNS, ROWS = 5, 3


def main() -> None:
    path = source_path(CITY)
    parts = path.parent / "parts"
    parts.mkdir(parents=True, exist_ok=True)
    west, south, east, north = REGIONS[CITY]
    width, height = (east - west) / COLUMNS, (north - south) / ROWS
    found, stamp = {}, ""
    for column in range(COLUMNS):
        for row in range(ROWS):
            part = parts / f"{column}_{row}.json.gz"
            if not part.exists():
                left, bottom = west + column * width, south + row * height
                content = fetch(build_query((left, bottom, left + width, bottom + height)))
                if "remark" in json.loads(content):
                    print("Faltam partes. Rode de novo.", flush=True)
                    raise SystemExit(3)
                part.write_bytes(gzip.compress(content))
                print(f"parte {column},{row}", flush=True)
                time.sleep(5)
            answer = json.loads(gzip.decompress(part.read_bytes()))
            stamp = answer["osm3s"]["timestamp_osm_base"]
            found |= {(element["type"], element["id"]): element for element in answer["elements"]}
    whole = {"osm3s": {"timestamp_osm_base": stamp}, "elements": list(found.values())}
    path.write_bytes(gzip.compress(json.dumps(whole).encode()))
    for part in parts.iterdir():
        part.unlink()
    parts.rmdir()
    print(f"{CITY}: {len(found)} elementos de {stamp}", flush=True)


if __name__ == "__main__":
    main()
