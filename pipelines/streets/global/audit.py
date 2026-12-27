import argparse
import csv
import functools
import json
import os
import struct
import zlib
from collections import Counter
from concurrent.futures import ThreadPoolExecutor

ENTRY = struct.Struct("<HII")
FILE_LEVEL = 8
CELL_LEVEL = 13
PLACE_LEVEL = 7
GROUPS = ("near", "local", "minor")
EMPTY_BYTES = 200
SPARSE_BYTES_PER_PERSON = 0.15


@functools.lru_cache(4096)
def cell_sizes(folder, group, x, y):
    path = os.path.join(folder, group, str(x), f"{y}.bin")
    if not os.path.exists(path):
        return {}
    with open(path, "rb") as source:
        head = source.read(6)
        index = source.read(ENTRY.size * struct.unpack("<H", head[4:])[0])
    return {cell: length for cell, _, length in ENTRY.iter_unpack(index)}


def bytes_around(folder, group, longitude, latitude):
    size = 180.0 / (1 << CELL_LEVEL)
    column, row = int((longitude + 180.0) / size), int((90.0 - latitude) / size)
    shift = CELL_LEVEL - FILE_LEVEL
    mask = (1 << shift) - 1
    total = 0
    for x in range(column - 1, column + 2):
        for y in range(row - 1, row + 2):
            x %= 2 << CELL_LEVEL
            total += cell_sizes(folder, group, x >> shift, y >> shift).get((x & mask) | (y & mask) << shift, 0)
    return total


def places_in(path):
    with open(path, "rb") as source:
        return json.loads(zlib.decompress(source.read()))["places"]


def places(folder, pool):
    paths = [
        os.path.join(parent, name)
        for parent, _, names in os.walk(os.path.join(folder, str(PLACE_LEVEL)))
        for name in names
    ]
    return [place for found in pool.map(places_in, paths) for place in found]


def status_of(sizes, population):
    streets = sizes["near"] + sizes["local"]
    if streets < EMPTY_BYTES:
        return "empty"
    if sizes["local"] < SPARSE_BYTES_PER_PERSON * min(population, 50_000):
        return "sparse"
    return "ok"


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("streets")
    arguments.add_argument("places")
    arguments.add_argument("report")
    arguments.add_argument("--country")
    options = arguments.parse_args()

    def row_of(town):
        sizes = {group: bytes_around(options.streets, group, *town["point"]) for group in GROUPS}
        population = town.get("population") or 0
        return [
            status_of(sizes, population), town.get("country") or "", town["name"], population, *town["point"],
            *sizes.values(),
        ]

    with ThreadPoolExecutor(16) as pool:
        towns = [
            place for place in places(options.places, pool)
            if place["kind"] in ("town", "city", "capital")
            and options.country in (None, place.get("country"))
        ]
        rows = list(pool.map(row_of, towns))
    rows.sort(key=lambda row: (row[0] == "ok", row[0], -row[3]))
    with open(options.report, "w", encoding="utf-8", newline="") as target:
        writer = csv.writer(target)
        writer.writerow(["status", "country", "name", "population", "longitude", "latitude", *GROUPS])
        writer.writerows(rows)
    print(Counter(row[0] for row in rows))
    print(Counter(row[1] for row in rows if row[0] != "ok").most_common(15))


if __name__ == "__main__":
    main()
