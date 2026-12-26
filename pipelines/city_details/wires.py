import math
from collections import defaultdict

from shapely.geometry import Point

SHORTEST_SPAN_M = 7.0
LONGEST_SPAN_M = 45.0
SAMPLES = 8
ORNAMENTAL = {"lantern", "globe"}


def crosses_building(first: tuple, second: tuple, buildings) -> bool:
    return any(buildings.contains((first[0] + (second[0] - first[0]) * step / SAMPLES,
                                   first[1] + (second[1] - first[1]) * step / SAMPLES))
               for step in range(1, SAMPLES))


def build_wires(members: list, index, buildings) -> list:
    rows = defaultdict(list)
    ornamental = {member.chain for member in members if member.post.kind in ORNAMENTAL}
    for member in members:
        if member.chain not in ornamental:
            rows[member.chain, member.side, member.median_offset is None].append(member)
    wires = []
    for (chain, _, _), row in rows.items():
        row.sort(key=lambda member: chain.line.project(Point(member.post.final)))
        for first, second in zip(row, row[1:]):
            ends = first.post.final, second.post.final
            if not (first.post.overhead and second.post.overhead):
                continue
            if not SHORTEST_SPAN_M <= math.dist(*ends) <= LONGEST_SPAN_M:
                continue
            on_bridge = any(street.bridge and distance < street.half + 1.0
                            for end in ends for street, distance in index.near(end, 10.0))
            if not on_bridge and not crosses_building(*ends, buildings):
                wires.append(ends)
    return wires
