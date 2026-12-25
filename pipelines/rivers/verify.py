# /// script
# requires-python = ">=3.11"
# dependencies = ["pyshp==3.2.0", "shapely==2.2.0"]
# ///
import argparse
import json
import math
import zlib
from collections import Counter, defaultdict
from collections.abc import Iterable
from itertools import pairwise
from pathlib import Path

from shapely import Polygon, box
from shapely.geometry.base import BaseGeometry

import openstreetmap
from build import select_world
from datasets import (
    DATASETS,
    REGION_DECIMALS,
    REGIONS,
    WORLD,
    WORLD_BOUNDS,
    WORLD_DECIMALS,
    output_path,
)
from tiling import Bounds, Grid, Point, polygons_of, repair

EARTH_RADIUS = 6_371_008.8
LENGTH_TOLERANCE_METRES = {WORLD: 2.0, "recife": 0.05, "fernando_de_noronha": 0.05}
CITIES = {
    WORLD: {
        "Amazonas": {"Iquitos": (-73.25, -3.75), "Manaus": (-60.02, -3.14), "Santarém": (-54.71, -2.42)},
        "São Francisco": {"Pirapora": (-44.94, -17.35), "Petrolina": (-40.50, -9.40), "Penedo": (-36.58, -10.29)},
        "Nilo": {"Cartum": (32.53, 15.62), "Luxor": (32.64, 25.70), "Cairo": (31.23, 30.04)},
    },
    "recife": {
        "Rio Capibaribe": {
            "Paudalho": (-35.18, -7.90),
            "São Lourenço da Mata": (-35.02, -8.00),
            "Recife": (-34.88, -8.06),
        },
    },
    "fernando_de_noronha": {},
}
CITY_DISTANCE_METRES = {WORLD: 25_000, "recife": 2_000, "fernando_de_noronha": 2_000}


def distance(start: Point, end: Point) -> float:
    west, south, east, north = map(math.radians, (*start, *end))
    chord = math.sin((north - south) / 2) ** 2 + math.cos(south) * math.cos(north) * math.sin((east - west) / 2) ** 2
    return 2 * EARTH_RADIUS * math.asin(math.sqrt(chord))


def length_of(points: Iterable[Point]) -> float:
    return sum(distance(*segment) for segment in pairwise(points))


def segment_length_inside(start: Point, end: Point, bounds: Bounds) -> float:
    enter, leave = 0.0, 1.0
    for axis in (0, 1):
        low, high = bounds[axis], bounds[axis + 2]
        if start[axis] == end[axis]:
            if not low <= start[axis] <= high:
                return 0.0
            continue
        extent = end[axis] - start[axis]
        near, far = sorted(((low - start[axis]) / extent, (high - start[axis]) / extent))
        enter, leave = max(enter, near), min(leave, far)
    if enter >= leave:
        return 0.0
    if (enter, leave) == (0.0, 1.0):
        return distance(start, end)
    clipped = [
        (start[0] + (end[0] - start[0]) * fraction, start[1] + (end[1] - start[1]) * fraction)
        for fraction in (enter, leave)
    ]
    return distance(*clipped)


def length_inside(points: Iterable[Point], bounds: Bounds) -> float:
    return sum(segment_length_inside(*segment, bounds) for segment in pairwise(points))


def ring_area(ring: Iterable[Point]) -> float:
    total = 0.0
    origin = None
    for start, end in pairwise(ring):
        origin = math.radians(start[1]) if origin is None else origin
        south, north = math.radians(start[1]), math.radians(end[1])
        width, half = math.radians(end[0] - start[0]), (north - south) / 2
        ratio = math.sin(half) / half if half else 1.0
        middle = (south + north) / 2
        mean = math.sin(middle) * ratio
        total -= width * (mean - math.sin(origin))
    return EARTH_RADIUS**2 * abs(total)


def area_of(geometry: BaseGeometry) -> float:
    return sum(
        ring_area(polygon.exterior.coords) - sum(ring_area(hole.coords) for hole in polygon.interiors)
        for polygon in polygons_of(geometry)
    )


def distance_to_segment(point: Point, start: Point, end: Point) -> float:
    scale = math.cos(math.radians(point[1]))
    x, y = (end[0] - start[0]) * scale, end[1] - start[1]
    across, along = (point[0] - start[0]) * scale, point[1] - start[1]
    fraction = min(1.0, max(0.0, (across * x + along * y) / (x * x + y * y)))
    return math.radians(math.hypot(across - x * fraction, along - y * fraction)) * EARTH_RADIUS


def merge(intervals: list[tuple[float, float]]) -> list[tuple[float, float]]:
    merged = []
    for low, high in sorted(intervals):
        if merged and low <= merged[-1][1]:
            merged[-1] = merged[-1][0], max(merged[-1][1], high)
        else:
            merged.append((low, high))
    return merged


class Published:
    def __init__(self, directory: Path, grid: Grid, tracked_names: Iterable[str]):
        self.grid = grid
        self.lengths = Counter()
        self.areas = Counter()
        self.class_lengths = Counter()
        self.class_areas = Counter()
        self.line_ends = defaultdict(Counter)
        self.borders = defaultdict(lambda: ([], []))
        self.tracks = {name: [] for name in tracked_names}
        self.identities = defaultdict(set)
        self.tiles = self.lines = self.polygons = self.holes = self.bytes = 0
        self.outside = self.empty = self.open_rings = self.invalid = 0
        for path in directory.glob("*/*.bin"):
            content = path.read_bytes()
            tile = json.loads(zlib.decompress(content))
            limits = grid.box_of((int(path.parent.name), int(path.stem)))
            self.tiles += 1
            self.bytes += len(content)
            self.empty += not (tile["rivers"] or tile["areas"])
            for river in tile["rivers"]:
                self.add_river(river, limits)
            for area in tile["areas"]:
                self.add_area(area, limits)

    def count_outside(self, points: Iterable[Point], limits: Bounds) -> None:
        west, south, east, north = limits
        self.outside += sum(not (west <= x <= east and south <= y <= north) for x, y in points)

    def add_river(self, river: dict, limits: Bounds) -> None:
        points = [tuple(point) for point in river["points"]]
        length = length_of(points)
        self.lines += 1
        self.count_outside(points, limits)
        self.lengths[river["id"]] += length
        self.identities[river["id"]].add((river["name"], river["class"]))
        self.class_lengths[river["class"]] += length
        self.line_ends[river["id"]].update((points[0], points[-1]))
        if river["name"] in self.tracks:
            self.tracks[river["name"]].append(points)

    def add_area(self, area: dict, limits: Bounds) -> None:
        rings = [[tuple(point) for point in ring] for ring in area["rings"]]
        self.polygons += 1
        self.holes += len(rings) - 1
        self.open_rings += sum(ring[0] != ring[-1] or len(ring) < 4 for ring in rings)
        polygon = Polygon(rings[0], rings[1:])
        self.invalid += not polygon.is_valid
        size = area_of(polygon)
        self.areas[area["id"]] += size
        self.identities[area["id"]].add((area["name"], area["class"]))
        self.class_areas[area["class"]] += size
        for ring in rings:
            self.count_outside(ring, limits)
            for start, end in pairwise(ring):
                for axis in (0, 1):
                    if start[axis] == end[axis] and start[axis] in (limits[axis], limits[axis + 2]):
                        side = start[axis] == limits[axis]
                        interval = tuple(sorted((start[1 - axis], end[1 - axis])))
                        self.borders[area["id"], axis, start[axis]][side].append(interval)

    def mismatched_borders(self) -> int:
        limits = self.grid.bounds
        return sum(
            merge(before) != merge(after)
            for (_, axis, value), (before, after) in self.borders.items()
            if value not in (limits[axis], limits[axis + 2])
        )

    def loose_ends(self, source_ends: dict[int, set[Point]]) -> int:
        west, south, east, north = self.grid.bounds
        return sum(
            count == 1
            and end not in source_ends[feature]
            and end[0] not in (west, east)
            and end[1] not in (south, north)
            for feature, ends in self.line_ends.items()
            for end, count in ends.items()
        )


def print_table(title: str, unit: str, before: Counter, after: Counter, scale: float) -> None:
    print(f"{title:<20}{f'antes ({unit})':>16}{f'depois ({unit})':>16}")
    for name, value in [*before.most_common(), ("total", before.total())]:
        result = after.total() if name == "total" else after[name]
        print(f"{name:<20}{value / scale:>16.3f}{result / scale:>16.3f}")


def perimeter_of(geometry: BaseGeometry) -> float:
    return sum(
        length_of(ring.coords) for polygon in polygons_of(geometry) for ring in (polygon.exterior, *polygon.interiors)
    )


def count_differences(before: Counter, after: Counter, tolerances: dict[int, float]) -> tuple[int, float]:
    differences = {key: abs(before[key] - after[key]) for key in before.keys() | after.keys()}
    failures = sum(value > tolerances.get(key, 0.0) for key, value in differences.items())
    return failures, max(differences.values(), default=0.0)


def relation_ring_area(relation: dict, *roles: str) -> float:
    lines = openstreetmap.member_lines(relation, *roles)
    total = 0.0
    while lines:
        ring = lines.pop()
        while ring[0] != ring[-1]:
            following = next((line for line in lines if ring[-1] in (line[0], line[-1])), None)
            if following is None:
                return math.nan
            lines.remove(following)
            ring += following[1:] if following[0] == ring[-1] else following[-2::-1]
        total += ring_area(ring)
    return total


def count_bad_relations(region: str) -> int:
    failures = 0
    elements = {element["id"]: element for element in openstreetmap.read_area_elements(region) if "members" in element}
    for properties, geometry in openstreetmap.read_areas(region):
        if relation := elements.get(properties["id"]):
            expected = relation_ring_area(relation, "outer", "") - relation_ring_area(relation, "inner")
            failures += not math.isclose(expected, area_of(geometry), rel_tol=1e-6, abs_tol=0.5)
    return failures


def report_underground(region: str, published: Published) -> int:
    hidden = [
        element
        for element in openstreetmap.read_response(region)["elements"]
        if openstreetmap.is_underground(element["tags"])
    ]
    lines = [element for element in hidden if not openstreetmap.is_area(element)]
    length = sum(length_inside(openstreetmap.to_line(element["geometry"]), REGIONS[region]) for element in lines)
    print(f"Subterrâneos fora do mapa: {len(lines)} trechos, {length / 1e3:.3f} km, {len(hidden) - len(lines)} áreas")
    return sum(element["id"] in published.identities for element in hidden)


def verify(dataset: str, level: int) -> bool:
    if dataset == WORLD:
        grid = Grid(level, WORLD_DECIMALS, WORLD_BOUNDS)
        rivers, areas = select_world(level)
    else:
        grid = Grid(level, REGION_DECIMALS, REGIONS[dataset])
        rivers, areas = openstreetmap.read_rivers(dataset), openstreetmap.read_areas(dataset)
    published = Published(output_path(dataset) / str(level), grid, CITIES.get(dataset, {}))
    print(
        f"\n{dataset}, nível {level}: {published.tiles} blocos, {published.bytes / 1e6:.2f} MB, "
        f"{published.lines} trechos, {published.polygons} polígonos, {published.holes} furos"
    )

    limits = box(*grid.bounds)
    lengths, class_lengths, areas_before, class_areas = Counter(), Counter(), Counter(), Counter()
    source_ends = defaultdict(set)
    identifiers, identities = Counter(), defaultdict(set)
    area_tolerances = Counter()
    rounding_metres = math.radians(10**-grid.decimals / 2) * EARTH_RADIUS
    named_rivers = river_count = named_areas = area_count = holes = 0
    for properties, lines in rivers:
        river_count += 1
        identifiers[properties["id"]] += 1
        identities[properties["id"]].add((properties["name"], properties["class"]))
        named_rivers += properties["name"] is not None
        for line in lines:
            class_lengths[properties["class"]] += length_inside(line, grid.bounds)
            lengths[properties["id"]] += length_inside([grid.snap(point) for point in line], grid.bounds)
            source_ends[properties["id"]].update((grid.snap(line[0]), grid.snap(line[-1])))
    for properties, geometry in areas:
        area_count += 1
        identifiers[properties["id"]] += 1
        identities[properties["id"]].add((properties["name"], properties["class"]))
        named_areas += properties["name"] is not None
        holes += sum(len(polygon.interiors) for polygon in polygons_of(geometry))
        snapped = repair(geometry, grid.decimals).intersection(limits)
        class_areas[properties["class"]] += area_of(geometry.intersection(limits) if geometry.is_valid else snapped)
        areas_before[properties["id"]] += area_of(snapped)
        area_tolerances[properties["id"]] += perimeter_of(snapped) * rounding_metres

    print_table("rios", "km", class_lengths, published.class_lengths, 1e3)
    print_table("áreas", "km²", class_areas, published.class_areas, 1e6)
    length_tolerances = dict.fromkeys(lengths, LENGTH_TOLERANCE_METRES.get(dataset, 0.05))
    lost_lengths, worst_length = count_differences(lengths, published.lengths, length_tolerances)
    lost_areas, worst_area = count_differences(areas_before, published.areas, area_tolerances)
    print(f"Maior diferença por rio {worst_length:.4f} m, por área {worst_area:.4f} m²")
    print(f"Com nome: {named_rivers} de {river_count} rios, {named_areas} de {area_count} áreas")
    print(f"Furos na fonte: {holes}")

    checks = {
        "rios com comprimento perdido": lost_lengths,
        "áreas com superfície perdida": lost_areas,
        "pontas soltas no recorte": published.loose_ends(source_ends),
        "bordas de áreas diferentes entre vizinhos": published.mismatched_borders(),
        "anéis abertos": published.open_rings,
        "polígonos inválidos": published.invalid,
        "pontos fora do bloco": published.outside,
        "blocos vazios": published.empty,
        "identificadores repetidos": sum(count > 1 for count in identifiers.values()),
        "nomes ou classes trocados": sum(
            found != identities[identifier] for identifier, found in published.identities.items()
        ),
    }
    if dataset != WORLD:
        checks["relações com área diferente dos anéis"] = count_bad_relations(dataset)
        checks["subterrâneos publicados"] = report_underground(dataset, published)
    for name, cities in CITIES.get(dataset, {}).items():
        tracks = published.tracks[name]
        print(f"{name}: {sum(map(length_of, tracks)) / 1e3:.1f} km")
        for city, point in cities.items():
            segments = (segment for track in tracks for segment in pairwise(track))
            nearest = min((distance_to_segment(point, *segment) for segment in segments), default=math.inf)
            print(f"  a {nearest / 1e3:.1f} km de {city}")
            checks[f"{name} longe de {city}"] = int(nearest > CITY_DISTANCE_METRES.get(dataset, 2_000))
    failures = {name: count for name, count in checks.items() if count}
    print(f"Falhas: {failures or 'nenhuma'}", flush=True)
    return not failures


def main() -> None:
    parser = argparse.ArgumentParser(description="Verifica os blocos de rios e lagos publicados.")
    parser.add_argument("--dataset", choices=DATASETS, required=True)
    dataset = parser.parse_args().dataset
    levels = json.loads((output_path(dataset) / "metadata.json").read_text())["levels"]
    results = [verify(dataset, level) for level in levels]
    if not all(results):
        raise SystemExit("Verificação com falhas.")


if __name__ == "__main__":
    main()
