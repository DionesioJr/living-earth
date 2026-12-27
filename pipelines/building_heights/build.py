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

from calibrate import BUILT_PRESENCE, STATISTICS, area_class, area_m2, corrected, samples_of
from lots import Neighbourhood, describe
from tiles import (
    cache_folder,
    input_folder,
    output_folder,
    region_argument,
    tile_keys,
    write_atomically,
)

ADDED = ("estimated_height", "estimate_source", "front", "joined", "main_street", "crowding", "block", "old_town")
RASTER_SOURCE = "open_buildings_2_5d_2023"
FOOTPRINT_SOURCE = "footprint_one_floor"
ONE_FLOOR_M = 3.0
LARGEST_ONE_FLOOR_M2 = 150.0
LOWEST_ESTIMATE_M = 2.5
HIGHEST_BY_AREA_M = ((60.0, 9.0), (300.0, 15.0), (float("inf"), 60.0))
ATTRIBUTION = "Google Open Buildings 2.5D Temporal (CC BY 4.0)"


def estimate(building: dict, sample, calibration: dict) -> tuple[float, str] | None:
    area = area_m2(building["rings"])
    column = STATISTICS[calibration["statistic"]]
    raw = float(sample[column])
    if raw > 0 and sample[3] >= BUILT_PRESENCE:
        value = corrected(calibration["table"], area_class(area), raw)
        highest = next(height for limit, height in HIGHEST_BY_AREA_M if area < limit)
        return round(min(max(value, LOWEST_ESTIMATE_M), highest), 1), RASTER_SOURCE
    if area < LARGEST_ONE_FLOOR_M2:
        return ONE_FLOOR_M, FOOTPRINT_SOURCE
    return None


def counts_path(region: str, key: tuple[int, int]):
    return cache_folder(region) / "counts" / f"{key[0]}_{key[1]}.json"


def build_tile(job: tuple[str, tuple[int, int], dict, float]) -> bool:
    region, key, calibration, deadline = job
    if time.monotonic() > deadline:
        return False
    around = Neighbourhood(region, key)
    table = samples_of(region, key)
    counts = Counter()
    heights = []
    buildings = [{name: value for name, value in building.items() if name not in ADDED} for building in around.own]
    for index, building in enumerate(buildings):
        height = building["height"]
        if height is None and (found := estimate(building, table[index], calibration)):
            height, building["estimate_source"] = found
            building["estimated_height"] = height
            counts[found[1]] += 1
        else:
            counts["source" if height is not None else "unknown"] += 1
        heights.append(height)
    for building, fields in zip(buildings, describe(region, key, around, heights)):
        building.update(fields)
        counts.update(name for name in fields if name in ("main_street", "block", "old_town", "joined"))
    content = json.dumps({"buildings": buildings}, ensure_ascii=False, separators=(",", ":")).encode()
    write_atomically(output_folder(region) / str(key[0]) / f"{key[1]}.bin", zlib.compress(content, 9))
    write_atomically(counts_path(region, key), json.dumps(counts).encode())
    return True


def metadata_of(metadata: dict, calibration: dict, counts: Counter) -> dict:
    if ATTRIBUTION not in metadata["attribution"]:
        metadata["attribution"] += "; " + ATTRIBUTION
    report = calibration["reports"][calibration["statistic"]]
    metadata["estimated_heights"] = {
        "source": "Google Open Buildings 2.5D Temporal, camada building_height de 2023, cerca de 4 m",
        "license": "CC BY 4.0",
        "method": (
            "Só onde a fonte não tem altura. Mediana do raster nas células construídas do contorno, "
            "corrigida pela mediana da altura medida no levantamento do Recife por faixa de área e de valor do raster. "
            "Sem raster, um andar (3 m) para contornos abaixo de 150 m². Alturas medidas não mudam."
        ),
        "statistic": calibration["statistic"],
        "correction_area_limits_m2": calibration["area_limits_m2"],
        "correction_raster_to_height_m": calibration["table"],
        "reference_buildings": calibration["reference_count"],
        "error_on_held_out_tiles_raw": report["raw"],
        "error_on_held_out_tiles_corrected": report["corrected"],
        "counts": {name: counts[name] for name in (RASTER_SOURCE, FOOTPRINT_SOURCE, "unknown", "source")},
    }
    if "borrowed_from" in calibration:
        metadata["estimated_heights"]["correction_note"] = (
            "Cidade sem altura medida: a correção e os erros acima são os do levantamento do Recife, "
            "não foram medidos aqui."
        )
    metadata["front_of_houses"] = (
        "Frente virada para a rua mais próxima do OpenStreetMap, paredes geminadas pelos contornos vizinhos, "
        "conjuntos habitacionais por contornos iguais repetidos; sítios antigos em pipelines/building_heights/old_towns.json."
    )
    return metadata


def main() -> None:
    parser = argparse.ArgumentParser(description="Grava as alturas estimadas e a posição de cada casa no lote.")
    region_argument(parser)
    parser.add_argument("--seconds", type=float, default=540.0)
    parser.add_argument("--rebuild", action="store_true", help="refaz também os blocos prontos")
    options = parser.parse_args()
    region = options.region
    calibration = json.loads((cache_folder(region) / "calibration.json").read_text())
    keys = tile_keys(region)
    missing = [key for key in keys if not (cache_folder(region) / f"{key[0]}_{key[1]}.npy").exists()]
    if missing:
        raise SystemExit(f"Faltam {len(missing)} blocos amostrados. Rode sample.py.")
    source_metadata = json.loads((input_folder(region) / "metadata.json").read_text())
    output_folder(region).mkdir(parents=True, exist_ok=True)
    (output_folder(region) / "metadata.json").unlink(missing_ok=True)
    if options.rebuild:
        for key in keys:
            counts_path(region, key).unlink(missing_ok=True)
    deadline = time.monotonic() + options.seconds
    jobs = [(region, key, calibration, deadline) for key in keys if not counts_path(region, key).exists()]
    with Pool(options.workers, maxtasksperchild=200) as pool:
        left = sum(not done for done in pool.imap_unordered(build_tile, jobs, chunksize=4))
    if left:
        raise SystemExit(f"Faltam {left} blocos. Rode de novo para continuar.")
    counts = Counter()
    for key in keys:
        counts.update(json.loads(counts_path(region, key).read_text()))
    metadata = metadata_of(source_metadata, calibration, counts)
    content = (json.dumps(metadata, indent=2, ensure_ascii=False) + "\n").encode()
    write_atomically(output_folder(region) / "metadata.json", content)
    print(f"{region}: {len(keys)} blocos, {dict(counts)}")


if __name__ == "__main__":
    main()
