import json
import math
import zlib
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

from profile_rules import cross_fall_of, rule_of, width_of

FILE_THREADS = 32
LONGEST_PIECE_M = 8.0
ROUNDED_FROM_ORDER = 8
SHARPEST_DEG = 18.0
ARC_STEP_DEG = 8.0
DEVIATION_SHARE = 0.7
CONTINUES_DEG = 60.0
OVERLAP_SLACK_M = 0.5
METRES_PER_DEGREE_NORTH = 110_600.0
METRES_PER_DEGREE_EAST = 111_320.0 * math.cos(math.radians(-8.05))


def metres(start: tuple, end: tuple) -> tuple[float, float]:
    return (end[0] - start[0]) * METRES_PER_DEGREE_EAST, (end[1] - start[1]) * METRES_PER_DEGREE_NORTH


def length_of(start: tuple, end: tuple) -> float:
    return math.hypot(*metres(start, end))


def read_tiles(folder: Path) -> dict[tuple[int, int], dict]:
    paths = sorted(folder.glob("*/*.bin"))
    with ThreadPoolExecutor(FILE_THREADS) as threads:
        contents = threads.map(Path.read_bytes, paths)
        return {(int(path.parent.name), int(path.stem)): json.loads(zlib.decompress(data)) for path, data in zip(paths, contents)}


def turn_between(first: tuple[float, float], second: tuple[float, float]) -> float:
    return math.degrees(math.atan2(abs(first[0] * second[1] - first[1] * second[0]), first[0] * second[0] + first[1] * second[1]))


def rounded_line(points: list[tuple], uses: dict, half_width: float) -> list[tuple]:
    line = [points[0]]
    for before, corner, after in zip(points, points[1:], points[2:]):
        turn = turn_between(metres(before, corner), metres(corner, after))
        lengths = length_of(before, corner), length_of(corner, after)
        if uses[corner] > 1 or turn < SHARPEST_DEG or turn > 150 or min(lengths) < 0.5:
            line.append(corner)
            continue
        tangent = min(0.45 * min(lengths), DEVIATION_SHARE * half_width / math.sin(math.radians(turn) / 2))
        ends = [
            tuple(corner[axis] + (other[axis] - corner[axis]) * tangent / length for axis in (0, 1))
            for other, length in ((before, lengths[0]), (after, lengths[1]))
        ]
        steps = max(2, math.ceil(turn / ARC_STEP_DEG))
        for step in range(steps + 1):
            t = step / steps
            line.append(
                tuple(
                    round((1 - t) ** 2 * ends[0][axis] + 2 * t * (1 - t) * corner[axis] + t**2 * ends[1][axis], 7)
                    for axis in (0, 1)
                )
            )
    line.append(points[-1])
    return line


def densified(line: list[tuple]) -> list[tuple]:
    dense = [line[0]]
    for start, end in zip(line, line[1:]):
        length = length_of(start, end)
        if length < 0.05:
            continue
        pieces = math.ceil(length / LONGEST_PIECE_M)
        for piece in range(1, pieces):
            t = piece / pieces
            dense.append(tuple(round(start[axis] + (end[axis] - start[axis]) * t, 7) for axis in (0, 1)))
        dense.append(end)
    return dense


class Network:
    def __init__(self, tiles: dict):
        streets = [street for content in tiles.values() for street in content["streets"] if not street["tunnel"]]
        uses = defaultdict(int)
        for street in streets:
            last = len(street["points"]) - 1
            for index, point in enumerate(street["points"]):
                uses[tuple(point)] += 1 if index in (0, last) else 2
        uses = {point: (count + 1) // 2 if count == 2 else count for point, count in uses.items()}
        nodes: dict[tuple, int] = {}
        coordinates = []
        self.streets, self.lines = [], []
        segments = []
        for street in streets:
            points = [tuple(point) for point in street["points"]]
            if rule_of(street).order >= ROUNDED_FROM_ORDER:
                points = rounded_line(points, uses, width_of(street) / 2)
            line = []
            for point in densified(points):
                node = nodes.get(point)
                if node is None:
                    node = nodes[point] = len(coordinates)
                    coordinates.append(point)
                if not line or line[-1] != node:
                    line.append(node)
            if len(line) < 2:
                continue
            segments.extend((a, b, len(self.streets)) for a, b in zip(line, line[1:]))
            self.streets.append(street)
            self.lines.append(line)
        coordinates = np.array(coordinates)
        self.longitude, self.latitude = coordinates[:, 0], coordinates[:, 1]
        self.coordinates = coordinates
        self.x = self.longitude * METRES_PER_DEGREE_EAST
        self.y = self.latitude * METRES_PER_DEGREE_NORTH
        segments = np.array(segments, np.int64)
        self.a, self.b, self.way = segments[:, 0], segments[:, 1], segments[:, 2]
        self.length = np.maximum(np.hypot(self.x[self.b] - self.x[self.a], self.y[self.b] - self.y[self.a]), 0.05)
        rules = [rule_of(street) for street in self.streets]
        self.order = np.array([rule.order for rule in rules])[self.way]
        self.maximum_grade = np.array([rule.maximum_grade for rule in rules])[self.way]
        self.smoothing = np.array([rule.smoothing_m for rule in rules])[self.way]
        self.fidelity = np.array([rule.fidelity for rule in rules])[self.way]
        self.budget = np.array([rule.largest_correction_m for rule in rules])[self.way]
        self.crest = np.array([1 / (100 * rule.crest_k) for rule in rules])[self.way]
        self.sag = np.array([1 / (100 * rule.sag_k) for rule in rules])[self.way]
        self.half = np.array([width_of(street) / 2 for street in self.streets])[self.way]
        self.fall = np.array([cross_fall_of(street) for street in self.streets])[self.way]
        self.bridge = np.array([street["bridge"] for street in self.streets])[self.way]
        self.layer = np.array([street["layer"] for street in self.streets])[self.way]
        self.count = len(coordinates)
        self.arms = defaultdict(list)
        for segment, (a, b) in enumerate(zip(self.a, self.b)):
            self.arms[int(a)].append((segment, int(b)))
            self.arms[int(b)].append((segment, int(a)))

    def through_pairs(self) -> tuple[np.ndarray, np.ndarray]:
        first, second = [], []
        x, y = self.x.tolist(), self.y.tolist()
        for node, arms in self.arms.items():
            if len(arms) < 2:
                continue
            candidates = []
            for i, (one, p) in enumerate(arms):
                for other, q in arms[i + 1 :]:
                    turn = turn_between((x[node] - x[p], y[node] - y[p]), (x[q] - x[node], y[q] - y[node]))
                    if turn < CONTINUES_DEG:
                        score = turn + abs(int(self.order[one]) - int(self.order[other])) * 8
                        candidates.append((score, one, other))
            taken = set()
            for _, one, other in sorted(candidates):
                if one not in taken and other not in taken:
                    taken |= {one, other}
                    first.append((node, one))
                    second.append((node, other))
        return np.array(first, np.int64), np.array(second, np.int64)

    def neighbours_of(self, node: int, street: int) -> list[tuple | None]:
        line = self.lines[street]
        found = []
        for end, inner in ((line[0], line[1]), (line[-1], line[-2])):
            incoming = self.x[end] - self.x[inner], self.y[end] - self.y[inner]
            best = None
            for segment, other in self.arms[end]:
                if self.way[segment] == street:
                    continue
                turn = turn_between(incoming, (self.x[other] - self.x[end], self.y[other] - self.y[end]))
                if turn < CONTINUES_DEG and (best is None or turn < best[0]):
                    best = turn, other
            found.append(None if best is None else self.coordinates[best[1]].tolist())
        return found

    def overlaps(self, cell_m: float = 16.0) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
        x, y = self.x.tolist(), self.y.tolist()
        a, b, half = self.a.tolist(), self.b.tolist(), self.half.tolist()
        level = list(zip(self.bridge.tolist(), self.layer.tolist()))
        way = self.way.tolist()
        grid = defaultdict(list)
        for segment in range(len(a)):
            p, q, reach = a[segment], b[segment], half[segment]
            for column in range(int((min(x[p], x[q]) - reach) // cell_m), int((max(x[p], x[q]) + reach) // cell_m) + 1):
                for row in range(int((min(y[p], y[q]) - reach) // cell_m), int((max(y[p], y[q]) + reach) // cell_m) + 1):
                    grid[column, row].append(segment)
        nodes, segments, shares = [], [], []
        for node in range(self.count):
            near = {node} | {other for _, other in self.arms[node]}
            own = {level[segment] for segment, _ in self.arms[node]}
            ways = {way[segment] for segment, _ in self.arms[node]}
            for segment in grid.get((int(x[node] // cell_m), int(y[node] // cell_m)), ()):
                p, q = a[segment], b[segment]
                if node in (p, q) or level[segment] not in own or (way[segment] in ways and (p in near or q in near)):
                    continue
                east, north = x[q] - x[p], y[q] - y[p]
                t = ((x[node] - x[p]) * east + (y[node] - y[p]) * north) / max(east * east + north * north, 1e-6)
                if not -0.05 <= t <= 1.05:
                    continue
                t = min(max(t, 0.0), 1.0)
                if math.hypot(x[node] - x[p] - east * t, y[node] - y[p] - north * t) < half[segment] + OVERLAP_SLACK_M:
                    nodes.append(node)
                    segments.append(segment)
                    shares.append(t)
        return np.array(nodes, np.int64), np.array(segments, np.int64), np.array(shares)

    def crossings(self, cell_m: float = 32.0) -> list[tuple[int, int, float, float]]:
        x, y = self.x, self.y
        grid = defaultdict(list)
        cells = lambda segment: {
            (int(x[node] // cell_m), int(y[node] // cell_m)) for node in (self.a[segment], self.b[segment])
        }
        for segment in np.flatnonzero(~self.bridge):
            for cell in cells(segment):
                grid[cell].append(int(segment))
        found = []
        for upper in np.flatnonzero(self.bridge):
            p, q = self.a[upper], self.b[upper]
            for lower in {segment for cell in cells(upper) for segment in grid.get(cell, ())}:
                r, s = self.a[lower], self.b[lower]
                if len({p, q, r, s}) < 4 or self.layer[upper] <= self.layer[lower]:
                    continue
                east, north = x[q] - x[p], y[q] - y[p]
                across, along = x[s] - x[r], y[s] - y[r]
                area = east * along - north * across
                if abs(area) < 1e-6:
                    continue
                t = ((x[r] - x[p]) * along - (y[r] - y[p]) * across) / area
                u = ((x[r] - x[p]) * north - (y[r] - y[p]) * east) / area
                if 0 <= t <= 1 and 0 <= u <= 1:
                    found.append((int(upper), int(lower), float(t), float(u)))
        return found
