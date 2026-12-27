# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "scipy>=1.14"]
# ///
import argparse
import json
import math
import shutil
import time
import zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

from profile_network import FILE_THREADS, METRES_PER_DEGREE_EAST, METRES_PER_DEGREE_NORTH, Network, read_tiles
from profile_rules import CLEARANCE_M, RULES, SOURCE, width_of
from profile_solve import bridge_only, cross_drops, junction_grades, solve
from profile_terrain import Terrain

ROAD_LIFT_M = 0.35
LARGEST_TILT_M = 0.3
DECK_END_STEP_M = 0.55
DECK_LOWEST_END_M = 1.5
DECK_HIGHEST_END_M = 9.0
DECK_CROWN_M = 3.3
DECK_RAMP_SHARE = 0.22


def inside(ring: list, x: float, y: float) -> bool:
    found = False
    for (ax, ay), (bx, by) in zip(ring, ring[1:] + ring[:1]):
        if (ay > y) != (by > y) and x < ax + (y - ay) / (by - ay) * (bx - ax):
            found = not found
    return found


def deck_heights(details: Path, network: Network, terrain: Terrain) -> tuple[np.ndarray, np.ndarray]:
    bridged = np.unique(np.concatenate([network.a[network.bridge], network.b[network.bridge]]))
    found: dict[int, float] = {}
    scale = np.array([METRES_PER_DEGREE_EAST, METRES_PER_DEGREE_NORTH])
    decks = [bridge for content in read_tiles(details).values() for bridge in content.get("bridges", [])] if details else []
    for bridge in decks:
        ring = (np.array(bridge["rings"][0]) * scale).tolist()
        axis = np.array(bridge["axis"])
        start, end = axis * scale
        span = math.dist(start, end)
        if len(ring) < 3 or span < 1:
            continue
        ends = np.clip(terrain.sample(axis[:, 0], axis[:, 1]) + DECK_END_STEP_M, DECK_LOWEST_END_M, DECK_HIGHEST_END_M)
        rise = max(DECK_CROWN_M - ends.mean(), min(span / 150, 1.0))
        along = (end - start) / span
        for node in bridged:
            x, y = network.x[node], network.y[node]
            if inside(ring, x, y):
                t = min(max(float((np.array([x, y]) - start) @ along) / span, 0.0), 1.0)
                ramp = lambda value: (share := min(max(value / DECK_RAMP_SHARE, 0.0), 1.0)) * share * (3 - 2 * share)
                deck = ends[0] + (ends[1] - ends[0]) * t + rise * ramp(t) * ramp(1 - t)
                found[int(node)] = float(deck) - ROAD_LIFT_M + 0.02
    return np.array(list(found), np.int64), np.array(list(found.values()))


def annotate(network: Network, heights: np.ndarray, drops: np.ndarray) -> None:
    longitude, latitude = network.longitude.tolist(), network.latitude.tolist()
    centimetres = np.round(heights * 100).astype(int).tolist()
    grades = junction_grades(network, heights).tolist()
    x, y = network.x.tolist(), network.y.tolist()
    crown = drops.tolist()
    for index, (street, line) in enumerate(zip(network.streets, network.lines)):
        half = width_of(street) / 2
        axis = []
        for position, node in enumerate(line):
            start, end = line[max(position - 1, 0)], line[min(position + 1, len(line) - 1)]
            east, north = x[end] - x[start], y[end] - y[start]
            length = math.hypot(east, north) or 1.0
            rise = (grades[node][1] * east - grades[node][0] * north) / length * half
            rise = min(max(rise, -LARGEST_TILT_M), LARGEST_TILT_M)
            left, right = round((crown[node] - rise) * 1000), round((crown[node] + rise) * 1000)
            axis.append([longitude[node], latitude[node], centimetres[node], left, right])
        street["axis"] = axis
        for key, point in zip(("before", "after"), network.neighbours_of(line[0], index)):
            if point:
                street[key] = point


def grading(
    network: Network, heights: np.ndarray, drops: np.ndarray, terrain: Terrain, bed_m: float
) -> np.ndarray:
    grounded = ~network.bridge
    a, b = network.a[grounded], network.b[grounded]
    east = (network.y[a] - network.y[b]) / network.length[grounded]
    north = (network.x[b] - network.x[a]) / network.length[grounded]
    nodes, first = np.unique(np.concatenate([a, b]), return_index=True)
    east, north = np.concatenate([east, east])[first], np.concatenate([north, north])[first]
    half = np.concatenate([network.half[grounded]] * 2)[first]
    longitude, latitude, target = [], [], []
    for side in (-1.0, 0.0, 1.0):
        longitude.append(network.longitude[nodes] + east * side * half / METRES_PER_DEGREE_EAST)
        latitude.append(network.latitude[nodes] + north * side * half / METRES_PER_DEGREE_NORTH)
        target.append(heights[nodes] - drops[nodes] * abs(side) - bed_m)
    return terrain.grade(np.concatenate(longitude), np.concatenate(latitude), np.concatenate(target))


def publish(tiles: dict, source: Path, output: Path, profile: dict) -> int:
    for x in {x for x, _ in tiles}:
        (output / str(x)).mkdir(parents=True, exist_ok=True)

    def write(item: tuple) -> int:
        (x, y), content = item
        text = json.dumps(content, ensure_ascii=False, separators=(",", ":"))
        compressed = zlib.compress(text.encode(), 9)
        (output / str(x) / f"{y}.bin").write_bytes(compressed)
        return len(compressed)

    with ThreadPoolExecutor(FILE_THREADS) as threads:
        size = sum(threads.map(write, tiles.items()))
    metadata = json.loads((source / "metadata.json").read_text()) | {"profile": profile}
    (output / "metadata.json").write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n")
    return size


def statistics(network: Network, heights: np.ndarray, ground: np.ndarray) -> dict:
    offset = np.abs(heights - ground)
    grounded = ~bridge_only(network)
    return {
        "median_correction_m": round(float(np.median(offset[grounded])), 3),
        "p99_correction_m": round(float(np.quantile(offset[grounded], 0.99)), 3),
        "largest_correction_m": round(float(offset[grounded].max()), 2),
        "largest_bridge_height_over_ground_m": round(float((heights - ground)[~grounded].max(initial=0.0)), 2),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Calcula o perfil suave das ruas e o corte e aterro do relevo.")
    parser.add_argument("--streets", type=Path, required=True)
    parser.add_argument("--terrain", type=Path, required=True)
    parser.add_argument("--water", type=Path, required=True)
    parser.add_argument("--details", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--bed", type=float, default=0.0, help="quanto o terreno fica abaixo da pista, em metros")
    arguments = parser.parse_args()
    if arguments.output.resolve() == arguments.streets.resolve():
        raise SystemExit("A saída precisa ser uma pasta diferente da entrada.")
    started = time.monotonic()
    report = lambda text: print(f"[{time.monotonic() - started:6.0f} s] {text}", flush=True)
    tiles = read_tiles(arguments.streets)
    network = Network(tiles)
    report(f"{len(tiles)} blocos lidos")
    terrain = Terrain(arguments.terrain, arguments.water, network.longitude, network.latitude)
    ground = terrain.sample(network.longitude, network.latitude)
    deck_nodes, decks = deck_heights(arguments.details, network, terrain)
    heights = solve(network, ground, deck_nodes, decks, report)
    drops = cross_drops(network)
    annotate(network, heights, drops)
    shutil.rmtree(arguments.output / "grading", ignore_errors=True)

    delta = grading(network, heights, drops, terrain, arguments.bed)
    written, grading_size = terrain.publish(delta, arguments.output / "grading")
    changed = np.abs(delta[np.abs(delta) > 0.03])
    profile = {
        "standard": SOURCE,
        "clearance_m": CLEARANCE_M,
        "classes": {name: [rule.maximum_grade, rule.crest_k, rule.sag_k] for name, rule in RULES.items()},
        "heights": statistics(network, heights, ground),
        "grading": {"median_m": round(float(np.median(changed)), 3), "p99_m": round(float(np.quantile(changed, 0.99)), 3)},
    }
    size = publish(tiles, arguments.streets, arguments.output, profile)
    report(f"{size / 1e6:.1f} MB de ruas, {written} blocos de relevo ({grading_size / 1e6:.1f} MB)")
    print(json.dumps(profile["heights"] | profile["grading"]), flush=True)


if __name__ == "__main__":
    main()
