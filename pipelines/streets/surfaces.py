import math
from collections import Counter, defaultdict
from itertools import pairwise

from geography import Point, distance
from openstreetmap import UNPAINTABLE_SURFACES

CATEGORIES = {
    "asphalt": "asphalt",
    "paved": "asphalt",
    "chipseal": "asphalt",
    "concrete": "concrete",
    "concrete:plates": "concrete",
    "concrete:lanes": "concrete",
    "sett": "sett",
    "cobblestone": "sett",
    "unhewn_cobblestone": "sett",
    "paving_stones": "paving_stones",
    "grass_paver": "paving_stones",
    "unpaved": "unpaved",
    "compacted": "unpaved",
    "dirt": "unpaved",
    "earth": "unpaved",
    "ground": "unpaved",
    "mud": "unpaved",
    "sand": "unpaved",
    "clay": "unpaved",
    "dirt/sand": "unpaved",
    "gravel": "gravel",
    "fine_gravel": "gravel",
    "pebblestone": "gravel",
}
ESTIMATED_CLASSES = ("residential", "living_street")
VOTING_CLASSES = ("residential", "living_street", "unclassified")
DISTRICT_KINDS = ("suburb", "quarter", "neighbourhood", "village", "hamlet")
TOWN_KINDS = ("city", "town")
OUTSKIRTS_CLASSES = ("residential", "living_street", "unclassified", "service")
NEIGHBOUR_METRES = 350.0
FEWEST_NEIGHBOURS = 4
SHORTEST_EVIDENCE_METRES = 400.0
SMALLEST_SHARE = 0.7
OUTSKIRTS_METRES = 4_000.0
CELL_DEGREES = 0.004
INLAND_REACH_METRES = {"city": 2_000.0, "town": 2_000.0, "village": 600.0, "hamlet": 300.0}
INLAND_NOTE = (
    "untagged residential and living streets inside interior towns are drawn as cobblestone (paralelepípedo), "
    "the usual paving there; this is an assumption, not a source"
)
ESTIMATE_RULE = {
    "applies_to": list(ESTIMATED_CLASSES),
    "district": "nearest OpenStreetMap suburb, quarter, neighbourhood, village or hamlet",
    "neighbour_metres": NEIGHBOUR_METRES,
    "fewest_neighbours": FEWEST_NEIGHBOURS,
    "shortest_evidence_metres": SHORTEST_EVIDENCE_METRES,
    "smallest_share": SMALLEST_SHARE,
}


def length_of(points: list[Point]) -> float:
    return sum(distance(start, end) for start, end in pairwise(points))


def middle_of(points: list[Point]) -> Point:
    return points[len(points) // 2]


def cell_of(point: Point) -> tuple[int, int]:
    return math.floor(point[0] / CELL_DEGREES), math.floor(point[1] / CELL_DEGREES)


class Grid:
    def __init__(self):
        self.cells = defaultdict(list)

    def add(self, point: Point, value) -> None:
        self.cells[cell_of(point)].append((point, value))

    def around(self, point: Point, rings: int = 1):
        column, row = cell_of(point)
        for x in range(column - rings, column + rings + 1):
            for y in range(row - rings, row + rings + 1):
                yield from self.cells.get((x, y), ())


class Districts:
    def __init__(self, places: list[dict]):
        self.grid = Grid()
        self.centres = [place for place in places if place["kind"] in DISTRICT_KINDS]
        for place in self.centres:
            self.grid.add(place["point"], place["id"])

    def of(self, point: Point) -> int | None:
        near = list(self.grid.around(point, 6))
        best = min(near, key=lambda item: distance(point, item[0]), default=None)
        return best[1] if best else None


def estimate_surfaces(streets: list[dict], places: list[dict]) -> float:
    districts = Districts(places)
    mapped = Grid()
    for street in streets:
        category = CATEGORIES.get(street["marks"].get("surface"))
        if category and street["class"] in VOTING_CLASSES:
            point = middle_of(street["points"])
            mapped.add(point, (category, length_of(street["points"]), districts.of(point)))
    estimated = 0.0
    for street in streets:
        if street["class"] not in ESTIMATED_CLASSES or "surface" in street["marks"]:
            continue
        point = middle_of(street["points"])
        district = districts.of(point)
        metres, count = Counter(), 0
        for place, (category, length, other) in mapped.around(point):
            if other == district and distance(point, place) <= NEIGHBOUR_METRES:
                metres[category] += length
                count += 1
        total = sum(metres.values())
        if count < FEWEST_NEIGHBOURS or total < SHORTEST_EVIDENCE_METRES:
            continue
        category, winning = metres.most_common(1)[0]
        if category == "asphalt" or winning < SMALLEST_SHARE * total:
            continue
        street["marks"] |= {"surface": category, "surface_estimated": True}
        if category in UNPAINTABLE_SURFACES:
            street["marks"].pop("paint_from_m", None)
        estimated += length_of(street["points"])
    return round(estimated / 1000, 1)


def pave_inland_towns(streets: list[dict], places: list[dict]) -> float:
    centres = [(place["point"], INLAND_REACH_METRES[place["kind"]])
               for place in places if place["kind"] in INLAND_REACH_METRES]
    paved = 0.0
    for street in streets:
        if street["class"] not in ESTIMATED_CLASSES or "surface" in street["marks"]:
            continue
        point = middle_of(street["points"])
        if any(distance(point, centre) <= reach for centre, reach in centres):
            street["marks"] |= {"surface": "sett", "surface_estimated": True}
            street["marks"].pop("paint_from_m", None)
            paved += length_of(street["points"])
    return round(paved / 1000, 1)


def mark_outskirts(streets: list[dict], places: list[dict]) -> None:
    towns = [place["point"] for place in places if place["kind"] in TOWN_KINDS]
    for street in streets:
        if street["class"] not in OUTSKIRTS_CLASSES or not towns:
            continue
        point = middle_of(street["points"])
        if min(distance(point, town) for town in towns) > OUTSKIRTS_METRES:
            street["marks"]["outskirts"] = True
