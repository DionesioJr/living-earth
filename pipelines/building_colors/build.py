# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "pyproj>=3.7", "rasterio>=1.4", "shapely>=2.1"]
# ///
import argparse
import json
import shutil
import zlib
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy
import shapely

from colors import to_hex, to_lab
from outlines import polygons_of, read_buildings, tiles_of
from scenes import CBERS_SCENES, LEVEL, REGIONS, SENTINEL_SCENES, output_path, tagged_path

SMALLEST_ROOF_M2 = 150.0
LARGEST_DEVIATION = 6.0
AGREEING_SHARE = 2 / 3
SENSOR_LIMIT = 0.38
CLEAR_SHARE = 0.5
WORKERS = 6
SOURCES = {
    "recife": {
        "sensor": "CBERS-4A/WPM, imagem fusionada de 2 m (INPE), calibrada com Sentinel-2 L2A",
        "smallest_sample_m2": 12.0,
        "attribution": [
            "Cor dos telhados: CBERS-4A/WPM, INPE (CC BY 4.0), modificada",
            "contém dados modificados do Copernicus Sentinel 2024 a 2026",
        ],
        "license": "CC-BY-4.0; Copernicus Sentinel; ODbL-1.0",
    },
    "fernando_de_noronha": {
        "sensor": "Sentinel-2 L2A, 10 m (Copernicus)",
        "smallest_sample_m2": 50.0,
        "attribution": ["Cor dos telhados: contém dados modificados do Copernicus Sentinel 2025 e 2026"],
        "license": "Copernicus Sentinel; ODbL-1.0",
    },
}


def inland_source(region: str) -> dict:
    fused = bool(CBERS_SCENES[region])
    base = SOURCES["recife" if fused else "fernando_de_noronha"]
    return base if fused else base | {"attribution": ["Cor dos telhados: contém dados modificados do Copernicus Sentinel"]}


def source_of(region: str) -> dict:
    return SOURCES.get(region) or inland_source(region)


def scenes_of(region: str) -> list[str]:
    return CBERS_SCENES[region] or SENTINEL_SCENES[region]


def date_of(scene: str) -> str:
    return next(part for part in scene.split("_") if len(part) == 8 and part.isdigit())


def agreed_colors(samples: numpy.ndarray, smallest_sample: float) -> tuple[numpy.ndarray, numpy.ndarray]:
    valid = (samples[:, :, 0] >= smallest_sample) & (samples[:, :, 1] >= CLEAR_SHARE)
    colors = numpy.where(valid[..., None], samples[:, :, 2:5], numpy.nan)
    looks = to_lab(colors)
    center = numpy.full(looks.shape[1:], numpy.nan)
    seen = valid.any(axis=0)
    center[seen] = numpy.nanmedian(looks[:, seen], axis=0)
    near = valid & (numpy.linalg.norm(looks - center, axis=2) <= LARGEST_DEVIATION)
    agreeing = near.sum(axis=0)
    merged = numpy.where(near[..., None], colors, 0).sum(axis=0) / numpy.maximum(agreeing, 1)[:, None]
    saturated = merged.min(axis=1) > SENSOR_LIMIT
    merged[saturated] = merged[saturated].max(axis=1, keepdims=True)
    merged[(agreeing < 2) | (agreeing < valid.sum(axis=0) * AGREEING_SHARE)] = numpy.nan
    return merged, near


def color_tile(region: str, tile: tuple[int, int], cache: Path) -> tuple[tuple[int, int], list[dict], Counter]:
    buildings = [item for item in read_buildings(region, tile) if not str(item["id"]).startswith("aju:")]
    name = f"{tile[0]}_{tile[1]}"
    scenes, samples = [], []
    for scene in scenes_of(region):
        path = cache / region / f"sampled_{scene}.npz"
        if path.exists():
            with numpy.load(path) as stored:
                if name in stored:
                    scenes.append(scene)
                    samples.append(stored[name][: len(buildings)])
    statistics = Counter(prédios=len(buildings))
    measured = {}
    if len(samples) >= 2:
        stack = numpy.stack(samples)
        large = shapely.area(polygons_of(buildings)) >= SMALLEST_ROOF_M2
        merged, near = agreed_colors(stack, source_of(region)["smallest_sample_m2"])
        chosen = numpy.flatnonzero(large & numpy.isfinite(merged[:, 0]))
        measured = dict(zip(chosen.tolist(), to_hex(merged[chosen])))
        for scene, used in zip(scenes, near):
            statistics[f"cena {scene}"] += int(used[chosen].sum())
        statistics["pequenos demais"] += int((~large).sum())
    else:
        statistics["sem duas datas"] += len(buildings)
    statistics["telhado medido"] += len(measured)
    tagged = json.loads(tagged_path(region).read_text())["buildings"]
    records = []
    for index, building in enumerate(buildings):
        informed = tagged.get(building["id"], {})
        record = {"id": building["id"]}
        if index in measured:
            record |= {"roof": measured[index], "roof_source": "measured"}
        elif is_hex(informed.get("roof")):
            record |= {"roof": informed["roof"].upper(), "roof_source": "tagged"}
            statistics["telhado informado"] += 1
        if is_hex(informed.get("facade")):
            record |= {"facade": informed["facade"].upper(), "facade_source": "tagged"}
            statistics["fachada informada"] += 1
        if len(record) > 1:
            records.append(record)
    return tile, records, statistics


def is_hex(text: str | None) -> bool:
    return bool(text) and len(text) == 7 and text[0] == "#" and all(c in "0123456789abcdefABCDEF" for c in text[1:])


def describe(region: str, count: int, statistics: Counter) -> dict:
    dates = sorted({date_of(scene) for scene in scenes_of(region) if statistics[f"cena {scene}"]})
    source = source_of(region)
    attribution = source["attribution"] + ["cores de fachada: © colaboradores do OpenStreetMap, Overture Maps Foundation"]
    return {
        "source": source["sensor"],
        "attribution": "; ".join(attribution if statistics["fachada informada"] else source["attribution"]),
        "license": source["license"],
        "data_timestamp": f"{dates[-1][:4]}-{dates[-1][4:6]}-{dates[-1][6:]}T00:00:00Z",
        "image_period": f"{dates[0][:4]} a {dates[-1][:4]}",
        "image_dates": [f"{date[:4]}-{date[4:6]}-{date[6:]}" for date in dates],
        "color": "refletância da superfície multiplicada por 2, em sRGB",
        "smallest_roof_m2": SMALLEST_ROOF_M2,
        "level": LEVEL,
        "encoding": "zlib-json",
        "bounds": REGIONS[region],
        "count": count,
        "measured_roofs": statistics["telhado medido"],
        "tagged_roofs": statistics["telhado informado"],
        "tagged_facades": statistics["fachada informada"],
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Publica a cor de telhado e fachada dos prédios de uma região.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--cache", type=Path, required=True, help="pasta de arquivos intermediários")
    options = parser.parse_args()
    region, output = options.region, output_path(options.region)
    partial = output.with_name(output.name + ".partial")
    shutil.rmtree(partial, ignore_errors=True)
    partial.mkdir(parents=True)
    statistics, count, size = Counter(), 0, 0
    with ProcessPoolExecutor(WORKERS) as workers:
        tiles = tiles_of(region)
        for (x, y), records, found in workers.map(
            color_tile, [region] * len(tiles), tiles, [options.cache] * len(tiles), chunksize=8
        ):
            statistics += found
            if not records:
                continue
            content = json.dumps({"buildings": records}, separators=(",", ":")).encode()
            compressed = zlib.compress(content, 9)
            (partial / str(x)).mkdir(exist_ok=True)
            (partial / str(x) / f"{y}.bin").write_bytes(compressed)
            count += len(records)
            size += len(compressed)
    metadata = describe(region, count, statistics)
    (partial / "metadata.json").write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n")
    shutil.rmtree(output, ignore_errors=True)
    partial.rename(output)
    print(f"{region}: {count} prédios com cor, {size / 1e6:.2f} MB, {dict(statistics)}", flush=True)


if __name__ == "__main__":
    main()
