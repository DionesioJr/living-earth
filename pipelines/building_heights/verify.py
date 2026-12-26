# /// script
# requires-python = ">=3.11"
# ///
import argparse
import json
from multiprocessing import Pool

from tiles import input_folder, output_folder, read_buildings, region_argument, tile_keys

SOURCES = {"open_buildings_2_5d_2023", "footprint_one_floor"}
MOST_GROWTH = 1.3


def check_tile(job: tuple[str, tuple[int, int]]) -> tuple[int, int, int, int]:
    region, key = job
    before = read_buildings(input_folder(region), key)
    after = read_buildings(output_folder(region), key)
    changed = abs(len(before) - len(after))
    unmarked = estimated = 0
    for old, new in zip(before, after):
        changed += any(old[name] != new[name] for name in ("id", "height", "height_source", "rings"))
        if "estimated_height" in new:
            estimated += 1
            unmarked += new.get("estimate_source") not in SOURCES or new["height"] is not None
    return len(after), changed, estimated, unmarked


def size_of(folder) -> int:
    return sum(path.stat().st_size for path in folder.glob("*/*.bin"))


def main() -> None:
    parser = argparse.ArgumentParser(description="Confere as alturas estimadas.")
    region_argument(parser)
    options = parser.parse_args()
    region = options.region
    with Pool(options.workers) as pool:
        rows = pool.map(check_tile, [(region, key) for key in tile_keys(region)], chunksize=16)
    total, changed, estimated, unmarked = (sum(column) for column in zip(*rows))
    growth = size_of(output_folder(region)) / size_of(input_folder(region))
    metadata = json.loads((output_folder(region) / "metadata.json").read_text())
    failures = []
    if changed:
        failures.append(f"{changed} prédios perderam ou mudaram dado da fonte")
    if unmarked:
        failures.append(f"{unmarked} alturas estimadas sem marca")
    if growth > MOST_GROWTH:
        failures.append(f"os dados cresceram {growth - 1:.0%}")
    if "estimated_heights" not in metadata:
        failures.append("metadata sem estimated_heights")
    print(f"{region}: {total} prédios, {estimated} com altura estimada, tamanho {growth:.2f}x")
    for failure in failures:
        print("FALHA:", failure)
    raise SystemExit(bool(failures))


if __name__ == "__main__":
    main()
