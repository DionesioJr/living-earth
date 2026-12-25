# /// script
# requires-python = ">=3.11"
# dependencies = ["duckdb>=1.4", "numpy>=2", "shapely>=2.1"]
# ///
import argparse
import json
import math
import zlib
from collections import Counter, defaultdict
from pathlib import Path

import numpy
import shapely
from shapely import Polygon, STRtree, make_valid, orient_polygons, set_precision

from regions import CITY_SURVEYS, OVERTURE_RELEASE, REGIONS, city_path, output_path, overture_path
from sources import dataset_of, read_city, read_overture

LEVEL = 14
TILE_DEGREES = 180 / 2**LEVEL
DECIMALS = 7
DUPLICATE_OVERLAP = 0.2
HEIGHT_SOURCES = {"OpenStreetMap": "tagged", "Microsoft ML Buildings": "model"}
CITY_SURVEY_DATE = "2023-09-18"
PACK_EVERY = 50_000


def polygons_of(geometry: shapely.Geometry) -> list[Polygon]:
    if not geometry.is_valid:
        geometry = make_valid(geometry, method="structure", keep_collapsed=False)
    geometry = set_precision(geometry, 10**-DECIMALS)
    parts = getattr(geometry, "geoms", [geometry])
    return [part for part in parts if part.geom_type == "Polygon" and not part.is_empty]


def part_id(identifier: str, index: int) -> str:
    return f"{identifier}-{index + 1}" if index else identifier


def rings_of(polygon: Polygon) -> list[list[list[float]]]:
    oriented = orient_polygons(polygon)
    return [
        [[round(x, DECIMALS), round(y, DECIMALS)] for x, y in ring.coords]
        for ring in (oriented.exterior, *oriented.interiors)
    ]


def positive(value: float | None) -> float | None:
    return round(value, 2) if value is not None and value > 0 else None


class Tiles:
    def __init__(self, bounds: tuple[float, float, float, float]):
        self.bounds = bounds
        self.pending = defaultdict(list)
        self.packed = defaultdict(list)
        self.count = 0

    def add(self, polygon: Polygon, building: dict) -> bool:
        west, south, east, north = self.bounds
        center = polygon.centroid
        if not (west <= center.x <= east and south <= center.y <= north):
            return False
        tile = math.floor((center.x + 180) / TILE_DEGREES), math.floor((90 - center.y) / TILE_DEGREES)
        text = json.dumps(building | {"rings": rings_of(polygon)}, ensure_ascii=False, separators=(",", ":"))
        self.pending[tile].append(text.encode())
        self.count += 1
        if not self.count % PACK_EVERY:
            self.pack()
        return True

    def pack(self) -> None:
        for tile, records in self.pending.items():
            self.packed[tile].append(zlib.compress(b",".join(records), 1))
        self.pending.clear()


class City:
    def __init__(self, path: Path | None):
        polygons = []
        self.identifiers = []
        self.heights = []
        self.attributes = defaultdict(dict)
        self.named_areas = {}
        self.statistics = Counter()
        seen = set()
        for properties, parts in read_city(path) if path else ():
            self.statistics["feições"] += 1
            height = positive(properties["MDS"])
            index = 0
            for rings in parts:
                shell, *holes = [[point[:2] for point in ring] for ring in rings]
                for polygon in polygons_of(Polygon(shell, holes)):
                    key = hash((polygon.wkb, height))
                    if key in seen:
                        self.statistics["cópias exatas removidas"] += 1
                        continue
                    seen.add(key)
                    polygons.append(polygon)
                    self.identifiers.append(part_id(f"recife:{properties['OBJECTID']}", index))
                    self.heights.append(height)
                    index += 1
            self.statistics["sem polígono válido"] += not index
        self.geometries = numpy.array(polygons, dtype=object)
        self.tree = STRtree(self.geometries)

    def duplicates(self, candidates: list[Polygon]) -> set[int]:
        if not self.identifiers or not candidates:
            return set()
        geometries = numpy.array(candidates, dtype=object)
        first, second = self.tree.query(geometries, predicate="intersects")
        shared = shapely.area(shapely.intersection(geometries[first], self.geometries[second]))
        covered = numpy.zeros(len(candidates))
        numpy.add.at(covered, first, shared)
        found = set(numpy.nonzero(covered > DUPLICATE_OVERLAP * shapely.area(geometries))[0].tolist())
        inside, _ = self.tree.query(shapely.point_on_surface(geometries), predicate="intersects")
        return found | set(inside.tolist())

    def inherit(self, candidate: Polygon, building: dict) -> None:
        if not (building["kind"] or building["name"] or building["floors"]):
            return
        matches = self.tree.query(candidate, predicate="intersects").tolist()
        if not matches:
            return
        areas = shapely.area(shapely.intersection(candidate, self.geometries[matches]))
        largest = matches[int(areas.argmax())]
        if building["kind"]:
            centers = shapely.point_on_surface(self.geometries[matches])
            for match, inside in zip(matches, shapely.intersects(candidate, centers)):
                if inside or match == largest:
                    self.attributes[match]["kind"] = building["kind"]
        if building["name"] and areas.max() > self.named_areas.get(largest, 0):
            self.named_areas[largest] = areas.max()
            self.attributes[largest]["name"] = building["name"]
        if building["floors"]:
            tallest = max(matches, key=lambda match: self.heights[match] or 0)
            self.attributes[tallest]["floors"] = building["floors"]

    def publish_into(self, tiles: Tiles) -> int:
        del self.tree
        published = 0
        for index, (identifier, height) in enumerate(zip(self.identifiers, self.heights)):
            polygon, self.geometries[index] = self.geometries[index], None
            building = {
                "id": identifier,
                "name": None,
                "kind": None,
                "height": height,
                "height_source": "measured" if height else None,
                "floors": None,
                "min_height": None,
            }
            published += tiles.add(polygon, building | self.attributes.get(index, {}))
        return published


def to_building(row: dict) -> dict:
    height = positive(row["height"])
    return {
        "id": row["id"],
        "name": row["name"],
        "kind": row["class"] or row["subtype"],
        "height": height,
        "height_source": HEIGHT_SOURCES[dataset_of(row["sources"], "/properties/height")] if height else None,
        "floors": row["num_floors"] if row["num_floors"] and row["num_floors"] > 0 else None,
        "min_height": positive(row["min_height"]),
    }


def add_overture(region: str, city: City, tiles: Tiles, datasets: set[str]) -> Counter:
    statistics = Counter()
    for rows in read_overture(overture_path(region)):
        polygons, buildings = [], []
        for row in rows:
            datasets.update(entry["dataset"] for entry in row["sources"] if entry)
            parts = polygons_of(shapely.from_wkb(row["geometry"]))
            statistics["sem polígono válido"] += not parts
            for index, polygon in enumerate(parts):
                polygons.append(polygon)
                buildings.append(to_building(row) | {"id": part_id(row["id"], index)})
        duplicates = city.duplicates(polygons)
        for index, (polygon, building) in enumerate(zip(polygons, buildings)):
            if index in duplicates:
                statistics["repetidas do levantamento da prefeitura"] += 1
                city.inherit(polygon, building)
            elif tiles.add(polygon, building):
                statistics["publicadas"] += 1
            else:
                statistics["centro fora da região"] += 1
    return statistics


def write_atomically(path: Path, content: bytes) -> None:
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_bytes(content)
    temporary.replace(path)


def publish(tiles: Tiles, output: Path) -> int:
    size = 0
    tiles.pack()
    for x in {x for x, _ in tiles.packed}:
        (output / str(x)).mkdir(exist_ok=True)
    for (x, y), chunks in tiles.packed.items():
        buildings = b",".join(map(zlib.decompress, chunks))
        compressed = zlib.compress(b'{"buildings":[' + buildings + b"]}", 9)
        write_atomically(output / str(x) / f"{y}.bin", compressed)
        size += len(compressed)
    for path in output.glob("*/*.bin"):
        if (int(path.parent.name), int(path.stem)) not in tiles.packed:
            path.unlink()
    return size


def describe(region: str, datasets: set[str]) -> dict:
    sources = [f"Overture Maps {OVERTURE_RELEASE}, tema buildings"]
    attribution = [
        "© colaboradores do OpenStreetMap",
        "Overture Maps Foundation",
        "Google Open Buildings (CC BY 4.0)",
    ]
    if "Microsoft ML Buildings" in datasets:
        attribution.append("Microsoft Global ML Building Footprints (ODbL)")
    if region in CITY_SURVEYS:
        sources.append(f"Prefeitura do Recife, Dados Abertos, Edificações 3D (arquivo de {CITY_SURVEY_DATE})")
        attribution.append("Prefeitura do Recife / EMPREL, Portal de Dados Abertos (ODbL)")
    return {
        "source": "; ".join(sources),
        "attribution": "; ".join(attribution),
        "license": "ODbL-1.0",
        "data_timestamp": f"{OVERTURE_RELEASE[:10]}T00:00:00Z",
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera os blocos de edificações de uma região.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    bounds, output = REGIONS[region], output_path(region)

    tiles = Tiles(bounds)
    city = City(city_path(region) if region in CITY_SURVEYS else None)
    datasets = set()
    statistics = add_overture(region, city, tiles, datasets)
    published = city.publish_into(tiles)
    print(f"Prefeitura: {dict(city.statistics)}, publicadas {published}")
    print(f"Overture: {dict(statistics)}")
    del city

    output.mkdir(parents=True, exist_ok=True)
    (output / "metadata.json").unlink(missing_ok=True)
    size = publish(tiles, output)
    metadata = describe(region, datasets) | {"level": LEVEL, "encoding": "zlib-json", "bounds": bounds, "count": tiles.count}
    write_atomically(output / "metadata.json", (json.dumps(metadata, indent=2, ensure_ascii=False) + "\n").encode())
    print(f"{region}: {tiles.count} edificações, {len(tiles.packed)} blocos, {size / 1e6:.2f} MB", flush=True)


if __name__ == "__main__":
    main()
