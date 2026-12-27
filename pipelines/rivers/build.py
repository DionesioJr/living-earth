# /// script
# requires-python = ">=3.11"
# dependencies = ["pyshp==3.2.0", "shapely==2.2.0"]
# ///
import argparse
import json
import zlib
from collections import defaultdict
from collections.abc import Iterable
from pathlib import Path

from shapely import LineString
from shapely.geometry.base import BaseGeometry

import natural_earth
import openstreetmap
from datasets import (
    DATASETS,
    REGION_DECIMALS,
    REGION_LEVEL,
    REGIONS,
    WORLD,
    WORLD_BOUNDS,
    WORLD_DECIMALS,
    WORLD_LEVELS,
    output_path,
)
from tiling import Grid, Point, Tile, clip_area, clip_line

River = tuple[dict, list[list[Point]]]
Area = tuple[dict, BaseGeometry]
Tiles = dict[Tile, dict[str, list[str]]]


def write_atomically(path: Path, content: bytes) -> None:
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_bytes(content)
    temporary.replace(path)


def encode(feature: dict) -> str:
    return json.dumps(feature, ensure_ascii=False, separators=(",", ":"))


def collect_tiles(rivers: Iterable[River], areas: Iterable[Area], grid: Grid) -> Tiles:
    tiles = defaultdict(lambda: {"rivers": [], "areas": []})
    for properties, lines in rivers:
        for line in lines:
            for tile, points in clip_line(line, grid):
                tiles[tile]["rivers"].append(encode(properties | {"points": points}))
    for properties, geometry in areas:
        for tile, rings in clip_area(geometry, grid):
            tiles[tile]["areas"].append(encode(properties | {"rings": rings}))
    return tiles


def publish_tiles(tiles: Tiles, output: Path, remove_others: bool = True, compression: int = 9) -> int:
    size = 0
    for x in {x for x, _ in tiles}:
        (output / str(x)).mkdir(parents=True, exist_ok=True)
    for (x, y), content in tiles.items():
        text = f'{{"rivers":[{",".join(content["rivers"])}],"areas":[{",".join(content["areas"])}]}}'
        compressed = zlib.compress(text.encode(), compression)
        (output / str(x) / f"{y}.bin").write_bytes(compressed)
        size += len(compressed)
    for path in output.glob("*/*.bin") if remove_others else ():
        if (int(path.parent.name), int(path.stem)) not in tiles:
            path.unlink()
    return size


def select_world(level: int) -> tuple[list[River], list[Area]]:
    maximum_rank = WORLD_LEVELS[level]["maximum_rank"]
    tolerance = WORLD_LEVELS[level]["simplification_degrees"]
    rivers, areas = [], []
    for properties, lines in natural_earth.read_rivers():
        if maximum_rank is None or properties["rank"] <= maximum_rank:
            rivers.append((properties, [list(LineString(line).simplify(tolerance).coords) for line in lines]))
    for properties, geometry in natural_earth.read_areas():
        rank = properties.pop("rank")
        if maximum_rank is None or rank <= maximum_rank:
            areas.append((properties, geometry.simplify(tolerance) if tolerance else geometry))
    return rivers, areas


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera os blocos de rios e lagos do planeta ou de uma região.")
    parser.add_argument("--dataset", choices=DATASETS, required=True)
    dataset = parser.parse_args().dataset
    output = output_path(dataset)
    output.mkdir(parents=True, exist_ok=True)
    (output / "metadata.json").unlink(missing_ok=True)
    levels = WORLD_LEVELS if dataset == WORLD else [REGION_LEVEL]
    for level in levels:
        if dataset == WORLD:
            grid = Grid(level, WORLD_DECIMALS, WORLD_BOUNDS)
            rivers, areas = select_world(level)
        else:
            grid = Grid(level, REGION_DECIMALS, REGIONS[dataset])
            rivers, areas = openstreetmap.read_rivers(dataset), openstreetmap.read_areas(dataset)
        tiles = collect_tiles(rivers, areas, grid)
        size = publish_tiles(tiles, output / str(level))
        print(f"{dataset}, nível {level}: {len(tiles)} blocos, {size / 1e6:.2f} MB", flush=True)

    if dataset == WORLD:
        metadata = {
            "source": "Natural Earth 1:10m",
            "attribution": "Made with Natural Earth",
            "license": "Public domain",
            "data_timestamp": natural_earth.read_timestamp(),
            "encoding": "zlib-json",
            "levels": list(levels),
            "level_details": WORLD_LEVELS,
            "rank_source": "natural_earth_scalerank",
        }
    else:
        metadata = {
            "source": "OpenStreetMap (Overpass API)",
            "attribution": "© colaboradores do OpenStreetMap",
            "license": "ODbL-1.0",
            "data_timestamp": openstreetmap.read_timestamp(dataset),
            "encoding": "zlib-json",
            "levels": levels,
            "bounds": REGIONS[dataset],
            "rank_source": "waterway_class",
        }
    write_atomically(output / "metadata.json", (json.dumps(metadata, indent=2, ensure_ascii=False) + "\n").encode())
    print(f"{dataset}: dados de {metadata['data_timestamp']}", flush=True)


if __name__ == "__main__":
    main()
