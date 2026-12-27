import math
from collections import Counter

import numpy as np

from fronts import Fronts, spatial_order, stations, to_degrees, to_metres
from profile_rules import width_of
from split import CAR_CLASSES, on_the_ground
from widths import HAND_PAVED

VERTEX_STEP_M = 4.0
LARGEST_SHIFT_M = 2.0
CLEARANCE_M = 0.1
SMALLEST_SHIFT_M = 0.15
LARGEST_SLOPE = 0.25
INTRUSION_M = 0.5
CHECK_STEP_M = 4.0
NEAR_NODE_M = 10.0
CAUSES = ("gap_narrower_than_street", "fixed_junction_or_end", "needs_more_than_2_m", "irregular_front",
          "width_from_source_or_hand_paved", "bridge_or_other_level")


def shared_points(pieces: list[dict]) -> set:
    uses = Counter()
    for piece in pieces:
        points = piece["points"]
        for index, point in enumerate(points):
            uses[point] += 1 if index in (0, len(points) - 1) else 2
    return {point for point, count in uses.items() if count >= 2}


def held_points(pieces: list[dict]) -> set:
    return {point for piece in pieces if not on_the_ground(piece) or piece["name"] in HAND_PAVED
            for point in piece["points"]}


def densified(points: list, line: np.ndarray) -> tuple[np.ndarray, list[int]]:
    dense, originals = [line[0]], [0]
    for start, end in zip(line, line[1:]):
        parts = max(1, math.ceil(math.dist(start, end) / VERTEX_STEP_M))
        dense += [start + (end - start) * part / parts for part in range(1, parts + 1)]
        originals.append(len(dense) - 1)
    return np.array(dense), originals


def vertex_normals(line: np.ndarray) -> np.ndarray:
    steps = np.diff(line, axis=0)
    units = steps / np.maximum(np.hypot(*steps.T), 1e-9)[:, None]
    tangents = np.concatenate([units[:1], units[:-1] + units[1:], units[-1:]])
    tangents /= np.maximum(np.hypot(*tangents.T), 1e-9)[:, None]
    return np.stack([-tangents[:, 1], tangents[:, 0]], axis=1)


def wanted_shift(left: np.ndarray, right: np.ndarray, half: float) -> np.ndarray:
    fits = left + right >= 2 * half
    with np.errstate(invalid="ignore"):
        push = np.maximum(half - right, 0) - np.maximum(half - left, 0)
        centred = (left - right) / 2
    shift = np.where(fits, push, centred)
    return np.clip(np.nan_to_num(shift), -LARGEST_SHIFT_M, LARGEST_SHIFT_M)


def tapered(offsets: np.ndarray, steps: np.ndarray, pinned: np.ndarray) -> np.ndarray:
    for order, behind in ((range(1, len(offsets)), -1), (range(len(offsets) - 2, -1, -1), 1)):
        for index in order:
            if pinned[index]:
                continue
            previous = index + behind
            room = LARGEST_SLOPE * steps[min(index, previous)]
            change = offsets[index] - offsets[previous]
            size = math.hypot(*change)
            if size > room:
                offsets[index] = offsets[previous] + change * room / size
    return offsets


def may_move(piece: dict) -> bool:
    return piece["class"] in CAR_CLASSES and on_the_ground(piece) and piece["name"] not in HAND_PAVED


def desired_offsets(piece: dict, fronts: Fronts) -> tuple[np.ndarray, np.ndarray, list[int], np.ndarray]:
    line = to_metres(piece["points"])
    dense, originals = densified(piece["points"], line)
    normals = vertex_normals(dense)
    (left, _), (right, _) = fronts.sides(line, dense, normals)
    shift = wanted_shift(left, right, width_of(piece) / 2 + CLEARANCE_M)
    return dense, normals * shift[:, None], originals, shift


def node_offsets(pieces: list[dict], desired: dict, shared: set, held: set) -> dict:
    found: dict = {}
    for number, (_, offsets, originals, _) in desired.items():
        for index, point in zip(originals, pieces[number]["points"]):
            if point in shared and point not in held:
                found.setdefault(point, []).append(offsets[index])
    moves = {}
    for point, wanted in found.items():
        pushing = [offset for offset in wanted if math.hypot(*offset) >= SMALLEST_SHIFT_M]
        if pushing:
            offset = np.mean(pushing, axis=0)
            moves[point] = offset * min(1.0, LARGEST_SHIFT_M / max(math.hypot(*offset), 1e-9))
    return moves


def with_offsets(points: list, dense: np.ndarray, offsets: np.ndarray, originals: list[int]) -> list:
    moved = to_degrees(dense + offsets)
    size = np.hypot(*offsets.T)
    kept = set(originals) | set(np.flatnonzero(size > 0.02).tolist())
    original = dict(zip(originals, points))
    return [original[index] if size[index] < 0.02 else moved[index] for index in sorted(kept)]


def move_axes(pieces: list[dict], fronts: Fronts) -> dict:
    shared, held = shared_points(pieces), held_points(pieces)
    movable = [number for number in spatial_order(pieces) if may_move(pieces[number])]
    desired = dict(zip(movable, fronts.map(desired_offsets, [pieces[number] for number in movable])))
    moves = node_offsets(pieces, desired, shared, held)
    moved_nodes = {point: to_degrees((to_metres([point])[0] + offset)[None, :])[0] for point, offset in moves.items()}
    moved = 0
    for number, piece in enumerate(pieces):
        points = piece["points"]
        if number not in desired:
            piece["points"] = [moved_nodes.get(point, point) for point in points]
            continue
        dense, offsets, originals, _ = desired[number]
        pinned = np.zeros(len(dense), bool)
        for index, point in zip(originals, points):
            if point in shared or point in held:
                pinned[index] = True
                offsets[index] = moves.get(point, 0.0)
        offsets = tapered(offsets, np.hypot(*np.diff(dense, axis=0).T), pinned)
        if np.hypot(*offsets.T).max() >= SMALLEST_SHIFT_M:
            piece["points"] = with_offsets(points, dense, offsets, originals)
            moved += 1
    return {"axes_moved": moved, "shared_nodes_moved": len(moves)}


def cause_of(piece: dict, left: float, right: float, half: float, near_fixed: bool) -> int:
    if not on_the_ground(piece):
        return 5
    if left + right < 2 * half - INTRUSION_M:
        return 0 if may_move(piece) and not piece["width"] or "width_from" in piece["marks"] else 4
    if not may_move(piece):
        return 4
    if near_fixed:
        return 1
    return 2 if half - min(left, right) > LARGEST_SHIFT_M else 3


def intrusions_of(task: tuple, fronts: Fronts) -> list[tuple]:
    piece, pinned = task
    line = to_metres(piece["points"])
    points, normals, _ = stations(line, CHECK_STEP_M)
    (left, left_hits), (right, right_hits) = fronts.sides(line, points, normals)
    half = width_of(piece) / 2
    found = []
    for index in np.flatnonzero(np.minimum(left, right) < half - INTRUSION_M):
        near = any(math.dist(points[index], line[node]) < NEAR_NODE_M for node in pinned)
        for distance, hit in ((left[index], left_hits[index]), (right[index], right_hits[index])):
            if distance < half - INTRUSION_M:
                found.append((hit, cause_of(piece, left[index], right[index], half, near)))
    return found


def remaining_intrusions(pieces: list[dict], fronts: Fronts) -> dict:
    fixed = shared_points(pieces)
    tasks = []
    for number in spatial_order(pieces):
        piece = pieces[number]
        if piece["class"] in CAR_CLASSES and not piece["tunnel"]:
            tasks.append((piece, [index for index, point in enumerate(piece["points"]) if point in fixed]))
    causes: dict[str, int] = {}
    for found in fronts.map(intrusions_of, tasks):
        for hit, cause in found:
            causes[hit] = min(cause, causes.get(hit, cause))
    counts = Counter(causes.values())
    return {name: counts[number] for number, name in enumerate(CAUSES)}
