import math
from collections import Counter
from difflib import SequenceMatcher

from audit_obstacles import located, samples
from audit_rules import CITY_MATCH_DEGREES, CITY_MATCH_M, DRAWN_WITHIN_M, LEVEL_CROSSING_M, NAME_MISMATCH_SHARE
from audit_rules import NEAR_STREET_M, NO_SIDEWALK_CLASSES, POLE_KINDS, RASTER_NEIGHBOUR_M, RASTER_WET_M, RIVER_WET_M
from audit_rules import SAMPLE_M, SIDEWALK_SEARCH_M, SIDEWALK_SHARE, SIGN_KINDS, TERRAIN_STEEPEST, TERRAIN_WINDOW_M
from audit_rules import UNPAVED_SURFACES, problem
from shapely.geometry import LineString, Point
from street_index import frame_at, plain

DRAWN_KINDS = {
    "crossing": {"crossing"}, "waste_bin": {"waste_bin", "recycling_bin"}, "sign": SIGN_KINDS,
    "bus_stop": {"bus_stop"}, "signal": {"signal"}, "light": POLE_KINDS,
}
SAME_NAME_RATIO = 0.8
ABBREVIATIONS = {"n": "nossa", "s": "senhora", "sra": "senhora", "nsa": "nossa senhora", "sta": "santa",
                 "sto": "santo", "dr": "doutor", "dra": "doutora", "prof": "professor", "des": "desembargador",
                 "gov": "governador", "pres": "presidente", "cel": "coronel", "cap": "capitao", "eng": "engenheiro",
                 "dep": "deputado", "sen": "senador", "gen": "general", "mal": "marechal", "pe": "padre"}
MISSING = {"crossing": "missing_crossing", "signal": "missing_signal", "sign": "missing_sign",
           "bus_stop": "missing_bus_stop", "waste_bin": "missing_bin", "light": "missing_light"}


def same_name(first: str, second: str) -> bool:
    short, full = sorted((expanded(first), expanded(second)), key=len)
    return short in full or SequenceMatcher(None, short, full).ratio() >= SAME_NAME_RATIO


def expanded(name: str) -> str:
    return " ".join(ABBREVIATIONS.get(word, word) for word in name.split())


def heading(line: LineString, along: float) -> float:
    _, (east, north) = frame_at(line, along)
    return math.degrees(math.atan2(north, east)) % 180


def angle_between(first: float, second: float) -> float:
    difference = abs(first - second) % 180
    return min(difference, 180 - difference)


def city_match(city, line: LineString, along: float, key: str) -> dict | None:
    spot = line.interpolate(along)
    direction = heading(line, along)
    found = []
    for segment, info, distance in city.near((spot.x, spot.y), CITY_MATCH_M):
        if angle_between(heading(segment, segment.project(spot)), direction) <= CITY_MATCH_DEGREES:
            found.append((info["key"] != key, distance, info["id"], info))
    return min(found, key=lambda item: item[:3])[3] if found else None


def surface_of(piece, info: dict | None) -> str:
    if piece.marks.get("surface_source") == "city_register":
        return "city"
    if "surface" in piece.marks and not piece.marks.get("surface_estimated"):
        return "openstreetmap"
    if piece.marks.get("surface_estimated"):
        return "estimated"
    return "city" if info and info["paved"] in ("S", "P", "N") else "unknown"


def check_surface(pieces: list, name: str, city, projection) -> tuple[list, dict]:
    known, dirt, names, matched = Counter(), 0.0, Counter(), 0.0
    key = plain(name)
    dirt_items = []
    for piece in pieces:
        for along, length in samples(piece.line, SAMPLE_M * 3):
            info = city_match(city, piece.line, along, key)
            known[surface_of(piece, info)] += length
            if not info:
                continue
            matched += length
            if info["key"] and not same_name(info["key"], key):
                names[info["name"]] += length
            share = {"N": 1.0, "P": 0.5}.get(info["paved"], 0.0)
            if share and piece.marks.get("surface") not in UNPAVED_SURFACES:
                dirt += length * share
                dirt_items.append({"id": info["id"], "paved": info["paved"],
                                   **located(projection, piece.line.interpolate(along).buffer(1))})
    total = sum(known.values()) or 1.0
    shares = {source: round(known[source] / total, 2) for source in ("openstreetmap", "city", "estimated", "unknown")}
    problems = [problem("dirt_drawn_paved", dirt / total, metres=dirt, items=dirt_items),
                problem("surface_unknown", shares["unknown"]),
                problem("surface_estimated", shares["estimated"])]
    other = sum(names.values())
    if matched and other / matched >= NAME_MISMATCH_SHARE:
        problems.append(problem("name_differs", 1, extra=names.most_common(1)[0][0], metres=other))
    return problems, {"surface": shares, "city_matched_m": round(matched)}


def check_sidewalk(pieces: list, tags_of: dict, sidewalks) -> tuple[list, dict]:
    unknown, total = 0.0, 0.0
    for piece in pieces:
        if piece.kind in NO_SIDEWALK_CLASSES or piece.bridge or piece.tunnel:
            continue
        total += piece.line.length
        if piece.marks.get("sidewalk") or tags_of.get(piece.id, {}).get("sidewalk_tagged"):
            continue
        walked = list(samples(piece.line, SAMPLE_M * 3))
        reach = piece.half + SIDEWALK_SEARCH_M
        beside = 0
        for along, _ in walked:
            spot = piece.line.interpolate(along)
            beside += any(True for _ in sidewalks.near((spot.x, spot.y), reach))
        if beside < SIDEWALK_SHARE * len(walked):
            unknown += piece.line.length
    share = unknown / total if total else 0.0
    return [problem("sidewalk_unknown", share, metres=unknown)], {"sidewalk_unknown_share": round(share, 2)}


def steep_stretches(heights: list[float], step: float) -> list[tuple[int, float]]:
    window = max(1, round(TERRAIN_WINDOW_M / step))
    if len(heights) <= window:
        return []
    found, last = [], -window
    for start in range(len(heights) - window):
        grade = abs(heights[start + window] - heights[start]) / (window * step)
        if grade > TERRAIN_STEEPEST and start - last >= window:
            found.append((start + window // 2, grade))
            last = start
    return found


def check_terrain(pieces: list, store) -> tuple[list, dict]:
    found, climbed = [], 0.0
    for piece in pieces:
        if not piece.on_the_ground or piece.line.length < TERRAIN_WINDOW_M:
            continue
        count = max(1, round(piece.line.length / 10))
        step = piece.line.length / count
        spots = [piece.line.interpolate(number * step) for number in range(count + 1)]
        heights = [store.height((spot.x, spot.y)) for spot in spots]
        if any(height is None for height in heights):
            continue
        climbed = max(climbed, max(heights) - min(heights))
        for number, grade in steep_stretches(heights, step):
            found.append({"id": piece.id, "grade": round(grade, 2),
                          **located(store.projection, spots[number].buffer(1))})
    found.sort(key=lambda item: -item["grade"])
    worst = found[0]["grade"] * 100 if found else 0.0
    return [problem("steep_terrain", len(found), worst, len(found), items=found)], {"height_range_m": round(climbed, 1)}


def wet_runs(flags: list[bool]) -> list[tuple[int, int]]:
    runs, start = [], None
    for number, wet in enumerate([*flags, False]):
        if wet and start is None:
            start = number
        elif not wet and start is not None:
            runs.append((start, number - start))
            start = None
    return runs


def deep_in_raster(store, point: tuple) -> bool:
    reach = RASTER_NEIGHBOUR_M
    return all(store.raster_wet((point[0] + east, point[1] + north))
               for east, north in ((0, 0), (reach, 0), (-reach, 0), (0, reach), (0, -reach)))


def check_water(pieces: list, store) -> list:
    found, seen = [], []
    for piece in pieces:
        if not piece.on_the_ground or "ford" in piece.marks:
            continue
        spots = [piece.line.interpolate(along) for along, _ in samples(piece.line, SAMPLE_M)]
        step = piece.line.length / len(spots)
        for wet, shortest in ((lambda point: store.river_wet(point), RIVER_WET_M),
                              (lambda point: deep_in_raster(store, point), RASTER_WET_M)):
            flags = [wet((spot.x, spot.y)) for spot in spots]
            for first, count in wet_runs(flags):
                middle = spots[first + count // 2]
                if count * step >= shortest and all(middle.distance(other) > 40 for other in seen):
                    seen.append(middle)
                    found.append({"id": piece.id, "metres": round(count * step, 1),
                                  **located(store.projection, middle.buffer(1))})
    metres = sum(item["metres"] for item in found)
    return [problem("water_without_bridge", len(found), metres, len(found), metres=metres, items=found)]


def crossing_points(line: LineString, tracks: list) -> list:
    points = []
    for track in tracks:
        hit = line.intersection(track)
        if not hit.is_empty:
            points += [part.representative_point() for part in getattr(hit, "geoms", [hit])]
    return points


def check_rail(pieces: list, store, marked) -> list:
    found, seen = [], []
    for piece in pieces:
        if not piece.on_the_ground or not piece.drivable:
            continue
        for spot in crossing_points(piece.line, store.rail(piece.line.bounds)):
            if any(spot.distance(other) <= 40 for other in seen):
                continue
            seen.append(spot)
            area = Point(spot.x, spot.y).buffer(LEVEL_CROSSING_M)
            if not any(True for _ in marked.near(area, "level_crossing")):
                found.append({"id": piece.id, **located(store.projection, spot.buffer(1))})
    return [problem("rail_without_crossing", len(found), count=len(found), items=found)]


def check_missing(pieces: list, way_ids: set, network, store, osm_points) -> tuple[list, dict]:
    nearby = {}
    for piece in pieces:
        for kind, identity, point in osm_points.near(piece.line.buffer(NEAR_STREET_M)):
            nearby[kind, identity] = point
    missing, present = {}, Counter()
    for (kind, identity), point in nearby.items():
        if kind not in MISSING:
            continue
        road = network.nearest(point, NEAR_STREET_M)
        if road is None or road.id not in way_ids:
            continue
        present[kind] += 1
        area = Point(point).buffer(DRAWN_WITHIN_M[kind])
        if not any(drawn in DRAWN_KINDS[kind] for drawn, _ in store.drawn(area)):
            longitude, latitude = store.projection.degrees(point)
            missing.setdefault(kind, []).append({"id": identity, "lon": longitude, "lat": latitude})
    problems = [problem(MISSING[kind], len(items), count=len(items), items=items) for kind, items in missing.items()]
    return problems, {"osm_points": dict(present), "osm_points_missing": {k: len(v) for k, v in missing.items()}}
