from collections import defaultdict
from itertools import pairwise

from profile_network import length_of

CAR_CLASSES = frozenset(
    (
        "motorway",
        "motorway_link",
        "trunk",
        "trunk_link",
        "primary",
        "primary_link",
        "secondary",
        "secondary_link",
        "tertiary",
        "tertiary_link",
        "unclassified",
        "residential",
        "living_street",
        "service",
        "busway",
        "road",
    )
)


def on_the_ground(street: dict) -> bool:
    return not street["bridge"] and not street["tunnel"] and street["layer"] == 0


def car_junctions(streets: list[dict]) -> set:
    ways = defaultdict(set)
    for street in streets:
        if street["class"] in CAR_CLASSES:
            for point in street["points"]:
                ways[point].add(street["id"])
    return {point for point, found in ways.items() if len(found) > 1}


def split_at_junctions(streets: list[dict]) -> list[dict]:
    junctions = car_junctions(streets)
    pieces = []
    for street in streets:
        points = street["points"]
        if street["class"] not in CAR_CLASSES or len(points) < 3:
            pieces.append(street | {"marks": dict(street["marks"]), "from_m": 0.0})
            continue
        cuts = [0, *(index for index in range(1, len(points) - 1) if points[index] in junctions), len(points) - 1]
        walked = 0.0
        for first, last in pairwise(cuts):
            part = points[first : last + 1]
            pieces.append(street | {"points": part, "marks": dict(street["marks"]), "from_m": walked})
            walked += sum(length_of(start, end) for start, end in pairwise(part))
    return pieces
