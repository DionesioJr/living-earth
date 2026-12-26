# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "shapely>=2.1"]
# ///
import argparse
import json
from multiprocessing import Pool

import numpy
import shapely
from shapely import STRtree

from ground import Frame, corridors_of
from tiles import REGIONS, input_folder, output_folder, read_tile, tile_keys

INSIDE_M = 0.4
MOST_ON_STREET = 0.005
SAMPLED_TILES = 80


def points_of(frame: Frame, steps: list[int]) -> numpy.ndarray:
    return frame.metres(numpy.cumsum(numpy.reshape(steps, (-1, 2)), axis=0) / 1e6)


def check_tile(job: tuple[str, tuple[int, int]]) -> tuple[int, int, int, int]:
    region, key = job
    buildings = read_tile(input_folder(region), key, "buildings")
    path = output_folder(region) / str(key[0]) / f"{key[1]}.bin"
    if not path.exists():
        return 0, 0, 0, int(bool(buildings))
    lots = read_tile(output_folder(region), key, "lots")
    frame = Frame(key)
    corridors = corridors_of(region, key, frame)
    tree = STRtree([corridor.buffer(-INSIDE_M) for corridor in corridors])
    middles, broken = [], 0
    for index, _, tags, steps in lots:
        points = points_of(frame, steps)
        broken += index >= len(buildings) or len(tags) not in (len(points), len(points) - 1)
        ends = numpy.roll(points, -1, axis=0)
        middles.extend((points[edge] + ends[edge]) / 2 for edge, tag in enumerate(tags[: len(points)]) if tag != "n")
    on_street = 0
    if middles and corridors:
        on_street = len(numpy.unique(tree.query(shapely.points(middles), predicate="intersects")[0]))
    return len(lots), on_street, broken, 0


def main() -> None:
    parser = argparse.ArgumentParser(description="Confere muros e quintais: fora da rua e ligados a uma casa.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--workers", type=int, default=8)
    options = parser.parse_args()
    region = options.region
    metadata = json.loads((output_folder(region) / "metadata.json").read_text())
    keys = tile_keys(region)
    missing = sum(not (output_folder(region) / str(x) / f"{y}.bin").exists() for x, y in keys)
    stride = max(1, len(keys) // SAMPLED_TILES)
    with Pool(options.workers) as pool:
        rows = pool.map(check_tile, [(region, key) for key in keys[::stride]])
    total, on_street, broken, _ = (sum(column) for column in zip(*rows))
    failures = []
    if missing:
        failures.append(f"{missing} blocos sem lotes")
    if broken:
        failures.append(f"{broken} registros quebrados")
    if total and on_street > MOST_ON_STREET * total:
        failures.append(f"{on_street} muros sobre a rua em {total} registros conferidos")
    if "counts" not in metadata or not metadata.get("illustrative"):
        failures.append("metadata sem contagem ou sem marca de ilustrativo")
    print(f"{region}: {len(keys)} blocos, {total} registros conferidos, {on_street} muros sobre a rua")
    for failure in failures:
        print("FALHA:", failure)
    raise SystemExit(bool(failures))


if __name__ == "__main__":
    main()
