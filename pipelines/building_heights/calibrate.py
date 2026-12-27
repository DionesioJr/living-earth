# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "shapely>=2.1"]
# ///
import argparse
import json
import math
from multiprocessing import Pool

import numpy
import shapely

from tiles import REFERENCE, cache_folder, input_folder, read_buildings, region_argument, tile_keys, write_atomically

METRES_PER_DEGREE = 111_195
AREA_LIMITS_M2 = (60, 120, 300, 1500)
HEIGHT_CLASSES_M = (0, 4, 7, 10, 20, 40, 1000)
BIN_M = 0.5
BINS = 120
FEWEST_SAMPLES = 80
BUILT_PRESENCE = 0.34
STATISTICS = {"p50": 0, "p85": 1}
FEWEST_REFERENCES = 2_000
LENDER = "recife"


def area_m2(rings: list) -> float:
    ring = numpy.asarray(rings[0])
    scale = math.cos(math.radians(ring[0, 1]))
    x = (ring[:, 0] - ring[0, 0]) * METRES_PER_DEGREE * scale
    y = (ring[:, 1] - ring[0, 1]) * METRES_PER_DEGREE
    return float(shapely.Polygon(numpy.column_stack((x, y))).area)


def area_class(area: float) -> int:
    return sum(area >= limit for limit in AREA_LIMITS_M2)


def samples_of(region: str, key: tuple[int, int]) -> numpy.ndarray:
    return numpy.load(cache_folder(region) / f"{key[0]}_{key[1]}.npy")


def truth_of(job: tuple[str, tuple[int, int]]) -> numpy.ndarray:
    region, key = job
    buildings = read_buildings(input_folder(region), key)
    table = samples_of(region, key)
    rows = [
        (building["height"], area_class(area_m2(building["rings"])), *table[index], (key[0] + key[1]) % 2)
        for index, building in enumerate(buildings)
        if building["height_source"] == "measured" and building["height"]
    ]
    return numpy.array(rows, dtype=numpy.float64).reshape(-1, 7)


def has_raster(rows: numpy.ndarray) -> numpy.ndarray:
    return rows[:, 3] > 0


def fit(rows: numpy.ndarray, column: int) -> list[list[float]]:
    table = []
    for group in range(len(AREA_LIMITS_M2) + 1):
        own = rows[(rows[:, 1] == group) & has_raster(rows)]
        bins = numpy.minimum((own[:, column] / BIN_M).astype(int), BINS - 1)
        order = numpy.argsort(bins, kind="stable")
        bins, truth = bins[order], own[order, 0]
        points, start = [], 0
        while start < len(bins):
            end = min(start + FEWEST_SAMPLES, len(bins))
            end = int(numpy.searchsorted(bins, bins[end - 1], side="right"))
            if len(bins) - end < FEWEST_SAMPLES:
                end = len(bins)
            middle = float(numpy.median(bins[start:end])) * BIN_M + BIN_M / 2
            points.append((middle, float(numpy.median(truth[start:end]))))
            start = end
        highest = 0.0
        curve = []
        for middle, value in points:
            highest = max(highest, value)
            curve.append([round(middle, 2), round(highest, 2)])
        table.append(curve)
    return table


def corrected(table: list, group: int, raw: float) -> float:
    xs, ys = zip(*table[group])
    return float(numpy.interp(raw, xs, ys))


def errors(truth: numpy.ndarray, estimate: numpy.ndarray) -> list[dict]:
    found = []
    for low, high in zip(HEIGHT_CLASSES_M, HEIGHT_CLASSES_M[1:]):
        own = (truth >= low) & (truth < high)
        if own.any():
            found.append(describe(f"{low} a {high} m", truth[own], estimate[own]))
    found.append(describe("todos", truth, estimate))
    return found


def describe(name: str, truth: numpy.ndarray, estimate: numpy.ndarray) -> dict:
    difference = estimate - truth
    return {
        "class": name,
        "count": int(truth.size),
        "bias_m": round(float(difference.mean()), 2),
        "mean_absolute_error_m": round(float(numpy.abs(difference).mean()), 2),
        "median_absolute_error_m": round(float(numpy.median(numpy.abs(difference))), 2),
        "within_3_m": round(float((numpy.abs(difference) <= 3).mean()), 3),
    }


def borrowed() -> dict:
    metadata = json.loads((REFERENCE / "regions" / LENDER / "buildings/metadata.json").read_text(encoding="utf-8"))
    found = metadata["estimated_heights"]
    statistic = found["statistic"]
    return {
        "statistic": statistic,
        "area_limits_m2": found["correction_area_limits_m2"],
        "table": found["correction_raster_to_height_m"],
        "reference_count": found["reference_buildings"],
        "borrowed_from": LENDER,
        "reports": {statistic: {"raw": found["error_on_held_out_tiles_raw"],
                                "corrected": found["error_on_held_out_tiles_corrected"]}},
    }


def calibrate(region: str, workers: int) -> dict:
    with Pool(workers) as pool:
        rows = numpy.concatenate(pool.map(truth_of, [(region, key) for key in tile_keys(region)], chunksize=16))
    if len(rows) < FEWEST_REFERENCES:
        return borrowed()
    training, testing = rows[rows[:, 6] == 0], rows[rows[:, 6] == 1]
    testing = testing[has_raster(testing)]
    reports = {}
    for name, column in STATISTICS.items():
        table = fit(training, 2 + column)
        estimate = numpy.array([corrected(table, int(row[1]), row[2 + column]) for row in testing])
        reports[name] = {
            "raw": errors(testing[:, 0], testing[:, 2 + column]),
            "corrected": errors(testing[:, 0], estimate),
        }
    chosen = min(reports, key=lambda name: reports[name]["corrected"][-1]["mean_absolute_error_m"])
    return {
        "statistic": chosen,
        "area_limits_m2": AREA_LIMITS_M2,
        "table": fit(rows, 2 + STATISTICS[chosen]),
        "reference_count": int(len(rows)),
        "share_without_raster": round(float(1 - has_raster(rows).mean()), 4),
        "reports": reports,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Mede o erro da altura por satélite contra o levantamento da cidade.")
    region_argument(parser)
    options = parser.parse_args()
    found = calibrate(options.region, options.workers)
    write_atomically(cache_folder(options.region) / "calibration.json", json.dumps(found, indent=1).encode())
    lender = f" (correção emprestada de {found['borrowed_from']})" if "borrowed_from" in found else ""
    print(f"referências {found['reference_count']}, escolhida {found['statistic']}{lender}")
    for name, report in found["reports"].items():
        for kind in ("raw", "corrected"):
            print(name, kind)
            for line in report[kind]:
                print("  ", line)


if __name__ == "__main__":
    main()
