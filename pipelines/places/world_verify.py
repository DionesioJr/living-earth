# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import json
import math
import os
import sys
import zlib
from functools import cache
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1] / "rivers"))

from search_records import normalize
from world_shards import PACK
from world_sources import OUTPUT

RIVER_LEVEL = 7
SEARCH_KM = 60

RIVERS = (
    ("Capibaribe", -8.04, -34.93), ("Amazonas|Amazon", -3.14, -59.9), ("Paraná", -27.4, -55.9), ("Magdalena", 7.2, -74.4),
    ("Orinoco", 8.1, -63.5), ("Mississippi", 35.15, -90.07), ("Hudson", 40.75, -74.02), ("Colorado", 36.1, -112.1),
    ("Yukon", 64.8, -141.2), ("São Lourenço|Saint-Laurent|St. Lawrence", 46.8, -71.2), ("Tâmisa|Tamisa|River Thames", 51.5, -0.12), ("Seine", 48.85, 2.35),
    ("Rhein", 50.94, 6.96), ("Danúbio|Donau|Danube", 48.22, 16.39), ("Volga|Волга", 48.7, 44.5), ("Tejo", 38.7, -9.1),
    ("Tevere", 41.9, 12.47), ("Nilo|Nile", 30.04, 31.23), ("Niger", 13.51, 2.11), ("Congo", -4.3, 15.3),
    ("Zambeze|Zambezi", -17.92, 25.85), ("Orange", -28.7, 17.5), ("Ganges", 25.31, 83.01), ("Yangtze", 30.58, 114.27),
    ("Mekong", 11.56, 104.93), ("Sumida", 35.7, 139.8), ("Han|Hangang|한강", 37.53, 126.95), ("Indus", 25.4, 68.37),
    ("Murray", -34.2, 142.15), ("Brisbane", -27.47, 153.03), ("Waikato", -37.8, 175.3), ("Ob", 55.0, 82.9),
)

PLACES = (
    ("Recife", -8.05, -34.88), ("Manaus", -3.1, -60.0), ("Cusco", -13.52, -71.97), ("Ushuaia", -54.8, -68.3),
    ("Aconcágua", -32.65, -70.01), ("Cartagena", 10.4, -75.5), ("Oaxaca", 17.07, -96.72), ("Central Park", 40.78, -73.97),
    ("Manhattan", 40.78, -73.97), ("Denali", 63.07, -151.0), ("Banff", 51.18, -115.57), ("Vancouver", 49.25, -123.1),
    ("Reykjavík", 64.14, -21.9), ("Montmartre", 48.886, 2.343), ("Heathrow", 51.47, -0.45), ("Mont Blanc", 45.83, 6.86),
    ("Sicília", 37.6, 14.0), ("Hallstatt", 47.56, 13.65), ("Trastevere", 41.89, 12.47), ("Santorini", 36.4, 25.4),
    ("Kilimanjaro", -3.07, 37.35), ("Zanzibar", -6.16, 39.2), ("Serengeti", -2.3, 34.8), ("Soweto", -26.25, 27.85),
    ("Timbuktu", 16.77, -3.0), ("Marrakech", 31.63, -8.0), ("Lalibela", 12.03, 39.04), ("Antananarivo", -18.9, 47.5),
    ("Everest", 27.99, 86.92), ("Shibuya", 35.66, 139.7), ("Fuji", 35.36, 138.73), ("Haneda", 35.55, 139.78),
    ("Ubud", -8.5, 115.26), ("Ha Long", 20.9, 107.1), ("Samarkand", 39.65, 66.96), ("Ulã Bator|Ulan Bator|Ulaanbaatar", 47.9, 106.9),
    ("Petra", 30.33, 35.44), ("Uluru", -25.34, 131.04), ("Bondi", -33.89, 151.27), ("Queenstown", -45.03, 168.66),
    ("Taiti|Tahiti", -17.65, -149.43), ("Honolulu", 21.3, -157.86), ("McMurdo", -77.85, 166.67), ("Longyearbyen", 78.22, 15.65),
)


@cache
def read(path: Path) -> bytes | None:
    return zlib.decompress(path.read_bytes()) if path.exists() else None


def tile_of(latitude: float, longitude: float, level: int) -> tuple[int, int]:
    size = 180 / 2**level
    return math.floor((longitude + 180) / size), math.floor((90 - latitude) / size)


def around(folder: Path, latitude: float, longitude: float, level: int, reach: int = 1):
    x, y = tile_of(latitude, longitude, level)
    for column in range(x - reach, x + reach + 1):
        for row in range(y - reach, y + reach + 1):
            content = read(folder / str(level) / str(column) / f"{row}.bin")
            if content:
                yield json.loads(content)


def distance_km(latitude: float, longitude: float, other_latitude: float, other_longitude: float) -> float:
    east = (other_longitude - longitude) * math.cos(math.radians(latitude))
    return math.hypot(east, other_latitude - latitude) * 111


def holds(text: str, names: str) -> bool:
    padded = f" {normalize(text)} "
    return any(f" {normalize(name)} " in padded for name in names.split("|"))


def has_river(folder: Path, names: str, latitude: float, longitude: float) -> str | None:
    for content in around(folder, latitude, longitude, RIVER_LEVEL):
        for feature in (*content["rivers"], *content["areas"]):
            if feature["name"] and holds(feature["name"], names):
                return feature["name"]
    return None


def shard_lines(folder: Path, shards: dict, query: str) -> list[str]:
    padded = f"{query} "
    name = next((padded[:end] for end in range(len(padded), 2, -1) if padded[:end] in shards), None)
    if not name:
        return []
    offset, length = shards[name]
    with (folder / "world" / PACK).open("rb") as pack:
        pack.seek(offset)
        return zlib.decompress(pack.read(length)).decode().splitlines()


def is_hit(fields: list[str], queries: list[str], latitude: float, longitude: float) -> bool:
    keys = fields[7].split(";")
    if distance_km(latitude, longitude, float(fields[5]), float(fields[6])) > SEARCH_KM:
        return False
    return any(f" {query} " in f" {key} " for query in queries for key in keys)


def search_places(folder: Path) -> list[list[str] | None]:
    shards = json.loads((folder / "world/metadata.json").read_text(encoding="utf-8"))["shards"]
    main_lines = zlib.decompress((folder / "places.bin").read_bytes()).decode().splitlines()
    wanted = [([normalize(name) for name in names.split("|")], *point) for names, *point in PLACES]
    found = [None] * len(wanted)

    def consider(index: int, lines: list[str]) -> None:
        queries, latitude, longitude = wanted[index]
        for line in lines:
            if found[index] is None and any(query in line for query in queries):
                fields = line.split("\t")
                if is_hit(fields, queries, latitude, longitude):
                    found[index] = fields

    for index, (queries, _, _) in enumerate(wanted):
        consider(index, main_lines)
        for query in queries:
            consider(index, shard_lines(folder, shards, query))
    return found


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8")
    output = Path(os.environ.get("EARTH_WORLD_OUTPUT") or OUTPUT)
    missing = 0
    print("Rios e lagos (nível 7)")
    for names, latitude, longitude in RIVERS:
        found = has_river(output / "rivers", names, latitude, longitude)
        missing += found is None
        name = names.split("|")[0]
        print(f"  {'presente' if found else 'FALTA   '}  {name}" + (f" ({found})" if found else ""))
    print("Lugares (busca)")
    for (names, _, _), fields in zip(PLACES, search_places(output / "places/search")):
        missing += fields is None
        shown = f" ({fields[0]}, {fields[2]}, {fields[1]})" if fields else ""
        print(f"  {'presente' if fields else 'FALTA   '}  {names.split('|')[0]}{shown}")
    total = len(RIVERS) + len(PLACES)
    print(f"{total - missing} de {total} presentes")


if __name__ == "__main__":
    main()
