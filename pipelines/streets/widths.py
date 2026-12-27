import math
from collections import defaultdict

import numpy as np

from fronts import Fronts, spatial_order, stations, to_metres
from profile_network import turn_between
from profile_rules import width_of
from split import CAR_CLASSES, on_the_ground

SAMPLE_M = 4.0
JUNCTION_MARGIN_M = 5.0
FEWEST_SAMPLES = 3
SMALLEST_TWO_SIDED_SHARE = 0.4
LOW_PERCENTILE = 25
WALK_SHARE_OF_GAP = 0.15
NARROWEST_WALK_M = 0.5
WIDEST_WALK_M = 1.2
NARROWEST_CAR_M = 2.8
LANE_FLOOR_M = 2.7
CLASS_FLOOR_M = {
    "motorway": 7.0,
    "trunk": 7.0,
    "primary": 6.0,
    "secondary": 5.5,
    "tertiary": 5.0,
    "busway": 6.0,
}
ONEWAY_FLOOR_SHARE = 0.6
SMALLEST_CHANGE_M = 0.25
LARGEST_STEP_M = 1.0
BELOW_OWN_EVIDENCE_M = 1.5
CONTINUES_DEG = 45.0
HAND_PAVED = {"Rua do Bom Jesus", "Avenida Rio Branco", "Avenida Marquês de Olinda"}


def may_narrow(street: dict) -> bool:
    return (
        street["class"] in CAR_CLASSES
        and on_the_ground(street)
        and not street["width"]
        and street["name"] not in HAND_PAVED
    )


def floor_of(street: dict) -> float:
    floor = CLASS_FLOOR_M.get(street["class"], NARROWEST_CAR_M)
    if street["oneway"]:
        floor = max(floor * ONEWAY_FLOOR_SHARE, NARROWEST_CAR_M)
    return max(floor, street["marks"].get("lanes", 0) * LANE_FLOOR_M)


def facade_gap(line: np.ndarray, fronts: Fronts) -> float | None:
    points, normals, _ = stations(line, SAMPLE_M, JUNCTION_MARGIN_M)
    if len(points) < FEWEST_SAMPLES:
        return None
    (left, _), (right, _) = fronts.sides(line, points, normals)
    gaps = left + right
    gaps = gaps[np.isfinite(gaps)]
    if len(gaps) < max(FEWEST_SAMPLES, SMALLEST_TWO_SIDED_SHARE * len(points)):
        return None
    return float(np.percentile(gaps, LOW_PERCENTILE))


def width_within(gap: float, floor: float, present: float) -> float:
    walk = min(max(gap * WALK_SHARE_OF_GAP, NARROWEST_WALK_M), WIDEST_WALK_M)
    return min(max(gap - 2 * walk, min(floor, present)), present)


def continuations(pieces: list[dict], lines: list[np.ndarray]) -> list[tuple[int, int]]:
    arms = defaultdict(list)
    for number, piece in enumerate(pieces):
        if piece["class"] in CAR_CLASSES:
            points = piece["points"]
            arms[points[0]].append((number, lines[number][0] - lines[number][1]))
            arms[points[-1]].append((number, lines[number][-1] - lines[number][-2]))
    pairs = []
    for found in arms.values():
        candidates = []
        for position, (one, inward) in enumerate(found):
            for other, outward in found[position + 1 :]:
                turn = turn_between(tuple(inward), tuple(-outward))
                if turn < CONTINUES_DEG:
                    renamed = pieces[one]["name"] != pieces[other]["name"]
                    candidates.append((turn + 90 * renamed, one, other))
        taken = set()
        for _, one, other in sorted(candidates):
            if one not in taken and other not in taken:
                taken |= {one, other}
                pairs.append((one, other))
    return pairs


def smoothed(widths: list[float], lowest: list[float], pairs: list[tuple[int, int]]) -> list[float]:
    widths = list(widths)
    neighbours = defaultdict(list)
    for one, other in pairs:
        neighbours[one].append(other)
        neighbours[other].append(one)
    pending = sorted(neighbours, key=lambda number: -widths[number])
    while pending:
        number = pending.pop()
        for other in neighbours[number]:
            wanted = max(widths[number] + LARGEST_STEP_M, lowest[other])
            if widths[other] > wanted + 0.01:
                widths[other] = wanted
                pending.append(other)
    return widths


def narrow_streets(pieces: list[dict], fronts: Fronts) -> dict:
    lines = [to_metres(piece["points"]) for piece in pieces]
    present = [width_of(piece) for piece in pieces]
    widths, lowest = list(present), list(present)
    report = {"pieces_that_may_narrow": 0, "measured": 0, "narrowed": 0}
    eligible = []
    for number in spatial_order(pieces):
        if may_narrow(pieces[number]):
            eligible.append(number)
            lowest[number] = min(floor_of(pieces[number]), present[number])
    report["pieces_that_may_narrow"] = len(eligible)
    for number, gap in zip(eligible, fronts.map(facade_gap, [lines[number] for number in eligible])):
        if gap is None:
            continue
        floor = lowest[number]
        report["measured"] += 1
        widths[number] = width_within(gap, floor, present[number])
        lowest[number] = max(floor, widths[number] - BELOW_OWN_EVIDENCE_M)
    widths = smoothed(widths, lowest, continuations(pieces, lines))
    narrowed_m = 0.0
    for piece, line, before, after in zip(pieces, lines, present, widths):
        if before - after >= SMALLEST_CHANGE_M and may_narrow(piece):
            piece["width"] = math.floor(after * 10) / 10
            piece["marks"]["width_from"] = "facades"
            report["narrowed"] += 1
            narrowed_m += float(np.hypot(*np.diff(line, axis=0).T).sum())
    report["narrowed_km"] = round(narrowed_m / 1000, 1)
    return report
