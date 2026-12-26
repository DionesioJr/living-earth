# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "shapely>=2.1"]
# ///
import argparse
import json
import time
import zlib
from collections import Counter
from multiprocessing import Pool

import shapely.ops

from ground import OpenStreetMap
from lots import Tile
from tiles import OUTPUT, REGIONS, input_folder, output_folder, source_path, tile_keys, write_atomically

ATTRIBUTION = "© colaboradores do OpenStreetMap"
OSM: dict[str, OpenStreetMap] = {}


def stamp_path(region: str, key: tuple[int, int]):
    return OUTPUT / "source/lots" / region / "done" / f"{key[0]}_{key[1]}.json"


def build_tile(job: tuple[str, tuple[int, int], float]) -> bool:
    region, key, deadline = job
    if time.monotonic() > deadline:
        return False
    if region not in OSM:
        OSM[region] = OpenStreetMap(region)
    tile = Tile(region, key, OSM[region])
    records = tile.records()
    content = json.dumps({"buildings": len(tile.own), "lots": records}, separators=(",", ":")).encode()
    write_atomically(output_folder(region) / str(key[0]) / f"{key[1]}.bin", zlib.compress(content, 9))
    counts = Counter(str(record[1]) for record in records)
    counts["edges_with_wall"] = sum(len(record[2]) - record[2].count("n") for record in records)
    counts["failed"] = tile.failed
    counts["gates"] = sum(record[2].count("f") > 0 for record in records)
    write_atomically(stamp_path(region, key), json.dumps(counts).encode())
    return True


def metadata_of(region: str, counts: Counter) -> dict:
    buildings = json.loads((input_folder(region) / "metadata.json").read_text())
    names = ["popular_lots", "middle_lots", "sparse_lots", "old_centre_lots", "vacant_lots", "osm_walls", "osm_fences", "osm_hedges"]
    return {
        "source": "Lotes desenhados pelo programa a partir de casas, ruas, água e áreas abertas; muros e cercas reais do OpenStreetMap (Overpass API)",
        "attribution": ATTRIBUTION,
        "license": "ODbL-1.0",
        "illustrative": True,
        "level": buildings["level"],
        "encoding": "zlib-json",
        "bounds": buildings["bounds"],
        "counts": {name: counts[str(kind)] for kind, name in enumerate(names)}
        | {"edges_with_wall": counts["edges_with_wall"], "lots_with_gate": counts["gates"], "houses_skipped_by_geometry": counts["failed"]},
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera muros, portões, quintais e terrenos baldios das casas baixas.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--seconds", type=float, default=520.0)
    parser.add_argument("--workers", type=int, default=8)
    parser.add_argument("--rebuild", action="store_true", help="refaz também os blocos prontos")
    parser.add_argument("--around", type=float, nargs=3, metavar=("LAT", "LON", "GRAUS"), help="só os blocos perto de um ponto")
    options = parser.parse_args()
    region = options.region
    if not source_path(region).exists():
        raise SystemExit("Falta o OpenStreetMap. Rode download.py.")
    keys = tile_keys(region)
    if options.around:
        latitude, longitude, reach = options.around
        size = 180 / 2**14
        keys = [
            key for key in keys
            if abs((key[0] + 0.5) * size - 180 - longitude) <= reach and abs(90 - (key[1] + 0.5) * size - latitude) <= reach
        ]
    if options.rebuild:
        for key in keys:
            stamp_path(region, key).unlink(missing_ok=True)
    deadline = time.monotonic() + options.seconds
    jobs = [(region, key, deadline) for key in keys if not stamp_path(region, key).exists()]
    with Pool(options.workers, maxtasksperchild=400) as pool:
        left = sum(not done for done in pool.imap_unordered(build_tile, jobs, chunksize=2))
    if left:
        raise SystemExit(f"Faltam {left} blocos. Rode de novo para continuar.")
    counts = Counter()
    for key in tile_keys(region):
        if stamp_path(region, key).exists():
            counts.update(json.loads(stamp_path(region, key).read_text()))
    content = (json.dumps(metadata_of(region, counts), indent=2, ensure_ascii=False) + "\n").encode()
    write_atomically(output_folder(region) / "metadata.json", content)
    print(f"{region}: {len(keys)} blocos, {dict(counts)}")


if __name__ == "__main__":
    main()
