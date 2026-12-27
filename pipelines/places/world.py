# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.2.0", "pyshp==3.2.0"]
# ///
import gzip
import json
import math
import multiprocessing
import shutil
import sys
import zlib
from collections import Counter, defaultdict
from itertools import batched
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1] / "rivers"))

from datasets import REGIONS
from names import AlternateNames, first_name, is_latin
from search_build import line_of
from search_records import Neighbours, normalize, record
from search_sources import INDEX
from search_world import World, read_tiles
from world_shards import publish_shards
from world_sources import CURRENT_PLACES, FEATURES, KINDS, PLACES_OUTPUT

LABEL_LEVEL = 7
CITY_POPULATION = 5_000
TOWN_POPULATION = 1_000
HIGH_PEAK_M = 3_000
MIDDLE_PEAK_M = 1_500
SAME_PLACE_KM = 10
SAME_LABEL_KM = 3
SAME_LARGE_LABEL_KM = 100
LARGE_KINDS = ("bay", "island")
MINIMUM_FREE_BYTES = 2 * 1024**3
WORKERS = 5
BATCH = 20_000
CONTEXT: tuple = ()


def read_feature(line: str) -> dict:
    identifier, name, plain, latitude, longitude, code, country, state, population, elevation = (
        line.rstrip("\n").split("\t")
    )
    return {
        "id": int(identifier),
        "name": name,
        "ascii": plain,
        "point": (float(longitude), float(latitude)),
        "code": code,
        "country": country,
        "state": state,
        "population": int(population),
        "elevation": int(elevation or 0),
    }


def kind_of(row: dict) -> str:
    kind = KINDS[row["code"]]
    if kind != "settlement":
        return kind
    return "city" if row["population"] >= CITY_POPULATION else "village"


def rank_of(row: dict, kind: str) -> int:
    if kind == "village":
        if row["population"] >= TOWN_POPULATION:
            return 12
        return 14 if row["code"] in ("PPLL", "PPLF") else 13
    if kind == "city":
        return 10
    if kind == "peak":
        return 11 if row["elevation"] >= HIGH_PEAK_M else 12 if row["elevation"] >= MIDDLE_PEAK_M else 13
    return {"neighbourhood": 13, "park": 13, "airport": 11}.get(kind, 12)


def in_region(point: tuple[float, float]) -> bool:
    longitude, latitude = point
    return any(west <= longitude <= east and south <= latitude <= north for west, south, east, north in REGIONS.values())


def tile_of(point: tuple[float, float], level: int) -> tuple[int, int]:
    size = 180 / 2**level
    x = min(2 ** (level + 1) - 1, math.floor((point[0] + 180) / size))
    return x, min(2**level - 1, math.floor((90 - point[1]) / size))


def read_searchable() -> Neighbours:
    near = Neighbours()
    for line in zlib.decompress(INDEX.read_bytes()).decode().splitlines():
        fields = line.split("\t")
        point = float(fields[6]), float(fields[5])
        for key in fields[7].split(";"):
            near.add(key, point)
    return near


def read_labelled() -> tuple[set[int], Neighbours]:
    identifiers, near = set(), Neighbours()
    for place in read_tiles():
        identifiers.add(abs(place["id"]))
        near.add(place["name"], tuple(place["point"]))
    return identifiers, near


def publish_labels(tiles: dict, output: Path) -> int:
    size = 0
    for x in {x for x, _ in tiles}:
        (output / str(x)).mkdir(parents=True, exist_ok=True)
    for (x, y), places in tiles.items():
        compressed = zlib.compress(f'{{"places":[{",".join(places)}]}}'.encode(), 9)
        (output / str(x) / f"{y}.bin").write_bytes(compressed)
        size += len(compressed)
    return size


def publish_metadata() -> None:
    metadata = json.loads((CURRENT_PLACES / "metadata.json").read_text(encoding="utf-8"))
    metadata["local_level"] = LABEL_LEVEL
    text = json.dumps(metadata, indent=2, ensure_ascii=False) + "\n"
    (PLACES_OUTPUT / "metadata.json").write_text(text, encoding="utf-8")


def process(lines: tuple[str, ...]) -> tuple[list, list, Counter]:
    world, alternates, searchable, identifiers, labelled = CONTEXT
    found, labels, searched = [], [], Counter()
    for row in map(read_feature, lines):
        kind = kind_of(row)
        if kind == "state":
            continue
        point, country = row["point"], row["country"]
        local = row["name"] if is_latin(row["name"]) else row["ascii"] or row["name"]
        name = first_name(alternates.brazilian.get(row["id"]), alternates.portuguese.get(row["id"]), local) or local
        name = " ".join(name.split())
        if not name:
            continue
        if not any(searchable.has(alias, point, SAME_PLACE_KM) for alias in {name, row["name"]}):
            state = world.states.get(f"{country}.{row['state']}")
            place = {"name": name, "kind": kind, "point": point, "population": row["population"], "country": country}
            item = world.record(place, state, (row["name"], row["ascii"]))
            found.append((item["keys"], line_of(item)))
            searched[kind] += 1
        limit = SAME_LARGE_LABEL_KM if kind in LARGE_KINDS else SAME_LABEL_KM
        if row["id"] in identifiers or in_region(point) or labelled.has(name, point, limit):
            continue
        label = {
            "name": name,
            "kind": kind,
            "rank": rank_of(row, kind),
            "point": [round(point[0], 4), round(point[1], 4)],
        }
        text = json.dumps(label, ensure_ascii=False, separators=(",", ":"))
        labels.append((tile_of(point, LABEL_LEVEL), (label["rank"], -row["population"]), text, kind, name, point))
    return found, labels, searched


def main() -> None:
    global CONTEXT
    PLACES_OUTPUT.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(PLACES_OUTPUT).free < MINIMUM_FREE_BYTES:
        raise SystemExit("Menos de 2 GB livres no disco. Nada foi gerado.")
    CONTEXT = (World(), AlternateNames(), read_searchable(), *read_labelled())
    lines, tiles, searched, shown, large = [], defaultdict(list), Counter(), Counter(), Neighbours()
    with gzip.open(FEATURES, "rt", encoding="utf-8") as source, multiprocessing.get_context("fork").Pool(WORKERS) as pool:
        for done, (found, labels, counts) in enumerate(pool.imap(process, batched(source, BATCH)), 1):
            lines += found
            searched += counts
            for tile, order, text, kind, name, point in labels:
                if kind in LARGE_KINDS:
                    if large.has(name, point, SAME_LARGE_LABEL_KM):
                        continue
                    large.add(name, point)
                tiles[tile].append((order, text))
                shown[kind] += 1
            if done % 20 == 0:
                print(f"{done * BATCH} lugares lidos", flush=True)
    ordered = {tile: [text for _, text in sorted(places)] for tile, places in tiles.items()}
    size = publish_labels(ordered, PLACES_OUTPUT / "local" / str(LABEL_LEVEL))
    print(f"Nomes no mapa: {dict(shown)}, {len(ordered)} blocos, {size / 1e6:.1f} MB", flush=True)
    count, size = publish_shards(lines, PLACES_OUTPUT / "search/world")
    print(f"Busca: {dict(searched)}, {count} partes, {size / 1e6:.1f} MB", flush=True)
    publish_metadata()


if __name__ == "__main__":
    main()
