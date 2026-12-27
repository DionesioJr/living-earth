# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4"]
# ///
import argparse
import json
import urllib.request
from concurrent.futures import ThreadPoolExecutor

import numpy
import rasterio
from rasterio.enums import Resampling
from rasterio.vrt import WarpedVRT
from rasterio.transform import from_bounds

from scenes import REGIONS, cbers_url, detail_of, scenes_path

CBERS_SEARCH = "https://data.inpe.br/bdc/stac/v1/search"
SENTINEL_SEARCH = "https://earth-search.aws.element84.com/v1/search"
PERIOD = "2020-01-01T00:00:00Z/2026-12-20T00:00:00Z"
CLIENT = "earth-building-colors-pipeline/1.0"
CBERS_SCENES_KEPT = 3
SENTINEL_PER_TILE = 6
CLOUDY_BRIGHTNESS = 190
PROBE_PIXELS = 400
WORST_CLOUD_SHARE = 0.15
WORST_EMPTY_SHARE = 0.05


def search(url: str, body: dict) -> list[dict]:
    headers = {"User-Agent": CLIENT, "Content-Type": "application/json"}
    with urllib.request.urlopen(urllib.request.Request(url, json.dumps(body).encode(), headers), timeout=120) as answer:
        return json.load(answer)["features"]


def probe(scene: str, bounds: tuple) -> tuple[float, float]:
    with rasterio.open(cbers_url(scene), overview_level=4) as source:
        grid = {"crs": "EPSG:4326", "transform": from_bounds(*bounds, PROBE_PIXELS, PROBE_PIXELS),
                "width": PROBE_PIXELS, "height": PROBE_PIXELS}
        with WarpedVRT(source, resampling=Resampling.average, src_nodata=0, nodata=0, **grid) as view:
            pixels = view.read()
    empty = pixels.max(axis=0) == 0
    cloudy = pixels.min(axis=0) > CLOUDY_BRIGHTNESS
    return float(empty.mean()), float(cloudy.mean())


def cbers_scenes(region: str) -> list[str]:
    body = {"collections": ["CB4A-WPM-PCA-FUSED-1"], "bbox": list(detail_of(region)), "datetime": PERIOD, "limit": 100}
    names = [item["id"].removeprefix("CBERS4A_WPM_PCA_RGB321_") for item in search(CBERS_SEARCH, body)]
    with ThreadPoolExecutor(4) as pool:
        probes = dict(zip(names, pool.map(lambda scene: probe(scene, detail_of(region)), names)))
    for name, (empty, cloudy) in sorted(probes.items()):
        print(f"CBERS {name}: {empty:.0%} vazio, {cloudy:.0%} nuvem sobre a cidade", flush=True)
    clear = [name for name, (empty, cloudy) in probes.items()
             if empty <= WORST_EMPTY_SHARE and cloudy <= WORST_CLOUD_SHARE]
    return sorted(sorted(clear, key=lambda name: (probes[name][1], -int(name[:8])))[:CBERS_SCENES_KEPT])


def sentinel_scenes(region: str) -> list[str]:
    body = {"collections": ["sentinel-2-l2a"], "bbox": list(REGIONS[region]), "datetime": PERIOD,
            "query": {"eo:cloud_cover": {"lt": 12}}, "limit": 200}
    found = [item for item in search(SENTINEL_SEARCH, body) if item["properties"].get("earthsearch:boa_offset_applied")]
    by_tile: dict[str, list] = {}
    for item in sorted(found, key=lambda item: item["properties"]["eo:cloud_cover"]):
        by_tile.setdefault(item["id"].split("_")[1], []).append(item["id"])
    return [scene for scenes in by_tile.values() for scene in scenes[:SENTINEL_PER_TILE]]


def main() -> None:
    parser = argparse.ArgumentParser(description="Escolhe as imagens de satélite mais limpas de uma cidade.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    path = scenes_path(region)
    path.parent.mkdir(parents=True, exist_ok=True)
    chosen = {"cbers": cbers_scenes(region), "sentinel": sentinel_scenes(region)}
    if not chosen["sentinel"]:
        raise SystemExit("Nenhuma imagem limpa do Sentinel-2.")
    path.write_text(json.dumps(chosen, indent=2))
    print(f"{region}: {chosen}", flush=True)


if __name__ == "__main__":
    main()
