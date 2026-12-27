import json
from collections import Counter
from datetime import date
from pathlib import Path

import numpy as np
import shapely

from fronts import stations, to_metres
from openstreetmap import UNPAINTABLE_SURFACES
from register import read_times, register_date
from split import CAR_CLASSES, on_the_ground
from surfaces import CATEGORIES

SAMPLE_M = 8.0
MATCH_M = 10.0
MATCH_DEGREES = 30.0
SMALLEST_MATCHED_SHARE = 0.5
SMALLEST_DIRT_SHARE = 0.5
SURFACE_OF_FLAG = {"N": "unpaved", "P": "gravel"}
DIRT_WEIGHT = {"N": 1.0, "P": 0.5}


class Register:
    def __init__(self, segments: Path, times: Path, plain):
        content = json.loads(segments.read_text(encoding="utf-8"))
        self.date: date = register_date(content)
        self.times = read_times(times)
        self.plain = plain
        lines, self.flags, self.names = [], [], []
        for feature in content["features"]:
            geometry, properties = feature["geometry"], feature["properties"]
            if not geometry:
                continue
            parts = geometry["coordinates"] if geometry["type"] == "MultiLineString" else [geometry["coordinates"]]
            for part in parts:
                for start, end in zip(part, part[1:]):
                    lines.append([start[:2], end[:2]])
                    self.flags.append(properties.get("FLGPAVINDP") or "X")
                    self.names.append(plain(properties.get("NLGPAVOFIC") or properties.get("NLOGRACONC") or ""))
        ends = to_metres(np.array(lines, float))
        self.tree = shapely.STRtree(shapely.linestrings(ends))
        steps = ends[:, 1] - ends[:, 0]
        self.headings = np.degrees(np.arctan2(steps[:, 1], steps[:, 0])) % 180

    def flags_along(self, line: np.ndarray, name: str) -> Counter:
        points, normals, _ = stations(line, SAMPLE_M)
        headings = np.degrees(np.arctan2(-normals[:, 0], normals[:, 1])) % 180
        spots = shapely.points(points)
        station, segment = self.tree.query(spots, predicate="dwithin", distance=MATCH_M)
        apart = np.abs(headings[station] - self.headings[segment]) % 180
        aligned = np.minimum(apart, 180 - apart) <= MATCH_DEGREES
        station, segment = station[aligned], segment[aligned]
        distances = shapely.distance(spots[station], self.tree.geometries[segment])
        best: dict = {}
        for index, found, distance in zip(station.tolist(), segment.tolist(), distances.tolist()):
            rank = (self.names[found] != name, distance, found)
            if index not in best or rank < best[index]:
                best[index] = rank
        counts = Counter(self.flags[rank[2]] for rank in best.values())
        counts["samples"] = len(points)
        return counts

    def surface_for(self, piece: dict) -> str | None:
        counts = self.flags_along(to_metres(piece["points"]), self.plain(piece["name"]))
        samples = counts.pop("samples")
        matched = sum(counts.values())
        if matched < SMALLEST_MATCHED_SHARE * samples:
            return None
        if sum(DIRT_WEIGHT.get(flag, 0.0) * count for flag, count in counts.items()) < SMALLEST_DIRT_SHARE * matched:
            return None
        return SURFACE_OF_FLAG["N" if counts["N"] >= counts["P"] else "P"]


def apply_register(pieces: list[dict], register: Register) -> dict:
    report = Counter()
    conflicts: dict[str, set] = {"osm_newer_kept": set(), "register_over_older_osm": set()}
    for piece in pieces:
        if piece["class"] not in CAR_CLASSES or not on_the_ground(piece):
            continue
        surface = register.surface_for(piece)
        if surface is None:
            continue
        marks = piece["marks"]
        present = marks.get("surface")
        if CATEGORIES.get(present) in ("unpaved", "gravel"):
            continue
        if present and not marks.get("surface_estimated"):
            stamp = register.times.get(piece["id"])
            if stamp and stamp > register.date:
                conflicts["osm_newer_kept"].add(piece["id"])
                continue
            conflicts["register_over_older_osm"].add(piece["id"])
        marks["surface"] = surface
        marks["surface_source"] = "city_register"
        marks.pop("surface_estimated", None)
        if surface in UNPAINTABLE_SURFACES:
            marks.pop("paint_from_m", None)
        report[surface] += 1
    return dict(report) | {"register_date": register.date.isoformat()} | {
        name: len(ways) for name, ways in conflicts.items()}
