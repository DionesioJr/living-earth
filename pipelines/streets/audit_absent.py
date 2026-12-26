import math
from collections import defaultdict

import audit_paths
import checklist
import shapely
from audit_obstacles import samples
from audit_rules import CITY_MISSING_M, CITY_MISSING_SHARE, CITY_PRESENT_M
from audit_sources import read_city_segments
from audit_tiles import read_pieces
from shapely import STRtree

SAMPLE_STEP_M = 10.0


def missing_share(city, network: STRtree) -> list[float]:
    points, owners = [], []
    for number, (line, _) in enumerate(city):
        for along, _ in samples(line, SAMPLE_STEP_M):
            points.append(line.interpolate(along))
            owners.append(number)
    covered, _ = network.query(shapely.points([(point.x, point.y) for point in points]), predicate="dwithin",
                               distance=CITY_PRESENT_M)
    present = set(covered.tolist())
    total, missing = defaultdict(int), defaultdict(int)
    for number, owner in enumerate(owners):
        total[owner] += 1
        missing[owner] += number not in present
    return [missing[number] / total[number] if total[number] else 0.0 for number in range(len(city))]


def absent_city_streets(projection) -> list[dict]:
    centre = projection.metres(*checklist.CENTRE)
    candidates = []
    for line, info in read_city_segments(projection).entries:
        spot = line.interpolate(0.5, normalized=True)
        away = math.dist((spot.x, spot.y), centre)
        if away <= checklist.RADIUS_M and line.length >= CITY_MISSING_M:
            candidates.append((line, info | {"away": away, "spot": (spot.x, spot.y)}))
    network = STRtree([piece.line for piece in read_pieces(projection)])
    found = defaultdict(lambda: {"metres": 0.0, "segments": []})
    for (line, info), share in zip(candidates, missing_share(candidates, network)):
        if share < CITY_MISSING_SHARE:
            continue
        longitude, latitude = projection.degrees(info["spot"])
        entry = found[info["name"] or f"sem nome {info['id']}", math.floor(info["away"] / 1000) + 1]
        entry["metres"] += line.length
        entry["segments"].append({"id": info["id"], "lon": longitude, "lat": latitude, "paved": info["paved"]})
    return [{"name": name, "ring": ring, "metres": round(entry["metres"]), "lat": entry["segments"][0]["lat"],
             "lon": entry["segments"][0]["lon"], "segments": entry["segments"][:20]}
            for (name, ring), entry in found.items()]
