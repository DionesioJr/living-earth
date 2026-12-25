# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy>=2", "pyproj>=3.7", "rasterio>=1.4", "shapely>=2.1"]
# ///
import argparse
import json
import zlib
from collections import Counter
from concurrent.futures import ProcessPoolExecutor

import shapely

from build import is_hex
from outlines import polygons_of, read_buildings, tiles_of
from scenes import REGIONS, output_path

WORKERS = 6


def check_tile(region: str, tile: tuple[int, int], smallest_roof: float) -> tuple[Counter, Counter]:
    counts, failures = Counter(), Counter()
    buildings = read_buildings(region, tile)
    counts["prédios"] = len(buildings)
    path = output_path(region) / str(tile[0]) / f"{tile[1]}.bin"
    if not path.exists():
        return counts, failures
    records = json.loads(zlib.decompress(path.read_bytes()))["buildings"]
    positions = {building["id"]: index for index, building in enumerate(buildings)}
    areas = shapely.area(polygons_of(buildings))
    failures["ids repetidos"] += len(records) - len({record["id"] for record in records})
    for record in records:
        counts["com cor"] += 1
        failures["sem cor nenhuma"] += "roof" not in record and "facade" not in record
        failures["id fora do bloco"] += record["id"] not in positions
        for part in ("roof", "facade"):
            if part in record:
                counts[part, record[f"{part}_source"]] += 1
                failures["cor malformada"] += not is_hex(record[part])
        if record.get("roof_source") == "measured" and record["id"] in positions:
            failures["telhado menor que o limite"] += areas[positions[record["id"]]] < smallest_roof
    return counts, failures


def main() -> None:
    parser = argparse.ArgumentParser(description="Verifica as cores publicadas dos prédios.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    metadata = json.loads((output_path(region) / "metadata.json").read_text())
    tiles = tiles_of(region)
    counts, failures = Counter(), Counter()
    with ProcessPoolExecutor(WORKERS) as workers:
        limits = [metadata["smallest_roof_m2"]] * len(tiles)
        for found, problems in workers.map(check_tile, [region] * len(tiles), tiles, limits, chunksize=16):
            counts += found
            failures += problems
    known = {f"{x}/{y}.bin" for x, y in tiles}
    published = {path.relative_to(output_path(region)).as_posix() for path in output_path(region).glob("*/*.bin")}
    failures["blocos sem prédios"] += len(published - known)
    for name, found in (
        ("count", counts["com cor"]),
        ("measured_roofs", counts["roof", "measured"]),
        ("tagged_roofs", counts["roof", "tagged"]),
        ("tagged_facades", counts["facade", "tagged"]),
    ):
        failures[f"{name} diferente do metadata"] += abs(found - metadata[name])
    share = counts["roof", "measured"] / counts["prédios"]
    print(f"{region}: {counts['roof', 'measured']} telhados medidos de {counts['prédios']} prédios ({share:.1%})")
    print(f"Sem cor medida: {counts['prédios'] - counts['roof', 'measured']}, blocos: {len(published)}")
    print(f"Falhas: {dict(+failures) or 'nenhuma'}", flush=True)
    if +failures:
        raise SystemExit("Verificação com falhas.")


if __name__ == "__main__":
    main()
