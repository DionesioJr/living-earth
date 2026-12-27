# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "shapely==2.1.2"]
# ///
import argparse
import json
import math
import zlib
from collections import Counter
from datetime import date
from itertools import pairwise
from pathlib import Path

import numpy as np
from geometry import Projection, polygons_of
from shapely import contains_xy
from shapely.geometry import LineString, Polygon, box

BOUNDS = (-34.895, -7.158, -34.79, -7.085)
LEVEL = 14
TILE_DEGREES = 180 / 2**LEVEL
VEGETATION_CELLS = 256
SECTIONS = ("floors", "quays", "roses", "bridges", "objects", "edges", "crossings", "wires", "halls")
ADRO = [
    (-34.88377, -7.11533), (-34.88338, -7.11493), (-34.88328, -7.11483), (-34.88291, -7.11449),
    (-34.88275, -7.1146), (-34.88304, -7.11501), (-34.88318, -7.11519), (-34.88326, -7.11549),
    (-34.88338, -7.11543),
]
ADRO_WALLS = (ADRO[0:4], ADRO[4:7])
CRUZEIRO = (-34.883322, -7.11509)
CEM_REIS = [(-34.88402, -7.11928), (-34.88332, -7.11928), (-34.88332, -7.11982), (-34.88402, -7.11982)]
FLOOR_CELL_DEGREES = 0.000025
CROSS_REACH_DEGREES = 0.00005
LAMP_SPACING_M = 16.0
BENCH_SPACING_M = 9.0
LIGHTHOUSE_CENTRE = (-34.796598, -7.148768)
LIGHTHOUSE_POINTS = [(-34.7965603, -7.1487824), (-34.7966029, -7.1487343), (-34.7966305, -7.1487884)]
FALSE_FOOTPRINTS = ("e1b7f3da", "35cdd760", "45e3")
CROSS = (("base", 1.6, 1.6, 1.2), ("plinth", 0.9, 0.9, 2.4), ("shaft", 0.22, 0.22, 7.4), ("arm", 1.2, 0.22, 6.3))
SHAFTS = (("joao_pessoa:farol_black", 2.3, 9.5), ("joao_pessoa:farol_white", 2.05, 18.5))
ATTRIBUTION = (
    "Centro de João Pessoa: © colaboradores do OpenStreetMap e Overture Maps Foundation (ODbL). Adro de São "
    "Francisco, Ponto de Cem Réis e Farol do Cabo Branco desenhados a partir de fotos do Wikimedia Commons"
)
ILLUSTRATIVE = (
    "posição exata dos muros do adro, do cruzeiro, dos postes e bancos do Ponto de Cem Réis e a altura do Farol "
    "do Cabo Branco em João Pessoa"
)


def tile_of(point) -> tuple[int, int]:
    return math.floor((point[0] + 180) / TILE_DEGREES), math.floor((90 - point[1]) / TILE_DEGREES)


def tile_box(tile: tuple[int, int]):
    x, y = tile
    west, north = x * TILE_DEGREES - 180, 90 - y * TILE_DEGREES
    return box(west, north - TILE_DEGREES, west + TILE_DEGREES, north)


def read_tile(path: Path) -> dict:
    return json.loads(zlib.decompress(path.read_bytes()))


def write_tile(path: Path, content: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(zlib.compress(json.dumps(content, ensure_ascii=False, separators=(",", ":")).encode(), 9))


def tile_path(folder: Path, tile: tuple[int, int]) -> Path:
    return folder / str(tile[0]) / f"{tile[1]}.bin"


def floor_pieces(ring: list, kind: str, order: int):
    area = Polygon(ring)
    west, south, east, north = area.bounds
    for column in range(math.floor(west / FLOOR_CELL_DEGREES), math.ceil(east / FLOOR_CELL_DEGREES)):
        for row in range(math.floor(south / FLOOR_CELL_DEGREES), math.ceil(north / FLOOR_CELL_DEGREES)):
            cell = box(column * FLOOR_CELL_DEGREES, row * FLOOR_CELL_DEGREES,
                       (column + 1) * FLOOR_CELL_DEGREES, (row + 1) * FLOOR_CELL_DEGREES)
            piece = area.intersection(cell)
            if piece.is_empty:
                continue
            tile = tile_of((piece.centroid.x, piece.centroid.y))
            for polygon in polygons_of(piece):
                rings = [[list(point) for point in polygon.exterior.coords[:-1]]]
                yield tile, {"kind": kind, "order": order, "rings": rings}


def along(start: tuple, end: tuple, spacing: float, inset: float, projection: Projection) -> list:
    line = LineString([projection.metres(*start), projection.metres(*end)])
    count = int((line.length - 2 * inset) // spacing) + 1
    return [projection.degrees(line.interpolate(inset + step * spacing).coords[0]) for step in range(count)]


def furniture(projection: Projection) -> list:
    north_west, north_east, south_east, south_west = CEM_REIS
    found = []
    for start, end, heading in ((north_west, north_east, 180.0), (south_west, south_east, 0.0)):
        found += [{"kind": "globe", "point": point, "heading": heading}
                  for point in along(start, end, LAMP_SPACING_M, 4.0, projection)]
    found += [{"kind": "bench", "point": point, "heading": 90.0}
              for point in along(north_west, south_west, BENCH_SPACING_M, 8.0, projection)]
    return found


def add_details(output: Path, projection: Projection, counts: Counter) -> None:
    changed: dict = {}

    def content(tile: tuple[int, int]) -> dict:
        if tile not in changed:
            path = tile_path(output, tile)
            changed[tile] = read_tile(path) if path.exists() else {name: [] for name in SECTIONS}
        return changed[tile]

    for ring, kind in ((ADRO, "walk_stone"), (CEM_REIS, "walk_concrete")):
        for tile, floor in floor_pieces(ring, kind, 9):
            content(tile)["floors"].append(floor)
            counts[f"centre_{kind}"] += 1
    for wall in ADRO_WALLS:
        for first, second in pairwise(wall):
            content(tile_of(first))["edges"].append({"kind": "wall", "line": [list(first), list(second)]})
            counts["centre_wall"] += 1
    for item in furniture(projection):
        content(tile_of(item["point"]))["objects"].append({**item, "point": list(item["point"])})
        counts[f"centre_{item['kind']}"] += 1
    for tile, found in changed.items():
        write_tile(tile_path(output, tile), found)


def replace_foreign_statue(folder: Path, counts: Counter) -> None:
    for path in folder.glob("*/*.bin"):
        content = read_tile(path)
        foreign = [item for item in content["objects"] if item["kind"] == "rio_branco"]
        if foreign:
            for item in foreign:
                item["kind"] = "bust"
            counts["recife_statue_replaced_by_bust"] += len(foreign)
            write_tile(path, content)


def open_the_churchyard(details: Path, counts: Counter) -> None:
    adro = Polygon(ADRO)
    for path in details.glob("*/*.bin"):
        content = read_tile(path)
        kept, changed = [], False
        for floor in content["floors"]:
            area = Polygon(floor["rings"][0], floor["rings"][1:]).buffer(0)
            if floor["order"] >= 9 or not area.intersects(adro):
                kept.append(floor)
                continue
            changed = True
            counts["centre_floor_cut_under_churchyard"] += 1
            for polygon in polygons_of(area.difference(adro)):
                rings = [[list(point) for point in ring.coords[:-1]] for ring in (polygon.exterior, *polygon.interiors)]
                kept.append(floor | {"rings": rings})
        objects = [item for item in content["objects"]
                   if not (item["kind"] == "monument" and math.dist(item["point"], CRUZEIRO) <= CROSS_REACH_DEGREES)]
        if changed or len(objects) != len(content["objects"]):
            write_tile(path, content | {"floors": kept, "objects": objects})
    heritage = details / "heritage.json"
    found = json.loads(heritage.read_text(encoding="utf-8"))
    found["replaced"] = [point for point in found["replaced"] if math.dist(point, CRUZEIRO) > CROSS_REACH_DEGREES]
    heritage.write_text(json.dumps(found, separators=(",", ":")), encoding="utf-8")


def clear_vegetation(folder: Path, counts: Counter) -> None:
    for ring in (ADRO, CEM_REIS):
        area = Polygon(ring)
        west, south, east, north = area.bounds
        first, last = tile_of((west, north)), tile_of((east, south))
        for x in range(first[0], last[0] + 1):
            for y in range(first[1], last[1] + 1):
                path = tile_path(folder, (x, y))
                if not path.exists():
                    continue
                raw = np.frombuffer(zlib.decompress(path.read_bytes()), np.uint8)
                planes = raw.reshape(3, VEGETATION_CELLS, VEGETATION_CELLS).copy()
                step = TILE_DEGREES / VEGETATION_CELLS
                longitudes = x * TILE_DEGREES - 180 + (np.arange(VEGETATION_CELLS) + 0.5) * step
                latitudes = 90 - y * TILE_DEGREES - (np.arange(VEGETATION_CELLS) + 0.5) * step
                inside = contains_xy(area, *np.meshgrid(longitudes, latitudes)) & (planes[0] > 0)
                planes[:, inside] = 0
                counts["vegetation_cells_cleared"] += int(inside.sum())
                path.write_bytes(zlib.compress(planes.tobytes(), 9))


def add_lighthouse(folder: Path, counts: Counter) -> None:
    tile = tile_of(LIGHTHOUSE_CENTRE)
    path = tile_path(folder, tile)
    content = read_tile(path)
    projection = Projection(BOUNDS)
    centre = np.array(projection.metres(*LIGHTHOUSE_CENTRE))
    known = {building["id"] for building in content["buildings"]}
    for identifier, radius, height in SHAFTS:
        if identifier in known:
            continue
        ring = []
        for point in LIGHTHOUSE_POINTS:
            away = np.array(projection.metres(*point)) - centre
            ring.append([round(value, 7) for value in projection.degrees(tuple(centre + away / np.linalg.norm(away) * radius))])
        content["buildings"].append({
            "id": identifier, "name": None, "kind": None, "height": None, "height_source": None, "floors": None,
            "min_height": None, "rings": [[*ring, ring[0]]], "estimated_height": height,
            "estimate_source": "described_from_photo", "front": 0,
        })
        counts["described_lighthouse_part"] += 1
    write_tile(path, content)
    lots = tile_path(folder.parent / "lots", tile)
    if lots.exists():
        write_tile(lots, read_tile(lots) | {"buildings": len(content["buildings"])})


def add_cross(folder: Path, counts: Counter) -> None:
    tile = tile_of(CRUZEIRO)
    path = tile_path(folder, tile)
    content = read_tile(path)
    projection = Projection(BOUNDS)
    centre = projection.metres(*CRUZEIRO)
    known = {building["id"] for building in content["buildings"]}
    for name, half_width, half_depth, height in CROSS:
        identifier = f"joao_pessoa:cruzeiro_{name}"
        if identifier in known:
            continue
        ring = [[round(value, 7) for value in projection.degrees((centre[0] + x, centre[1] + y))]
                for x, y in ((-half_width, -half_depth), (half_width, -half_depth), (half_width, half_depth),
                             (-half_width, half_depth))]
        content["buildings"].append({
            "id": identifier, "name": None, "kind": None, "height": None, "height_source": None, "floors": None,
            "min_height": None, "rings": [[*ring, ring[0]]], "estimated_height": height,
            "estimate_source": "described_from_photo", "front": 0,
        })
        counts["described_cross_part"] += 1
    write_tile(path, content)
    lots = tile_path(folder.parent / "lots", tile)
    if lots.exists():
        found = read_tile(lots)
        hidden = {index for index, building in enumerate(content["buildings"])
                  if building["id"].startswith(FALSE_FOOTPRINTS)}
        found["lots"] = [record for record in found["lots"] if record[0] not in hidden]
        write_tile(lots, found | {"buildings": len(content["buildings"])})


def update_metadata(path: Path, counts: Counter, extra: dict) -> None:
    metadata = json.loads(path.read_text(encoding="utf-8"))
    metadata |= extra
    metadata["counts"] = metadata.get("counts", {}) | dict(sorted(counts.items()))
    metadata["generated"] = date.today().isoformat()
    path.write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description="Acrescenta o centro de João Pessoa e o Farol do Cabo Branco.")
    parser.add_argument("region_folder", type=Path, help="pasta da região, já com os blocos gerados")
    region = parser.parse_args().region_folder
    details = region / "city_details"
    metadata = json.loads((details / "metadata.json").read_text(encoding="utf-8"))
    if ATTRIBUTION in metadata["attribution"]:
        print("joao_pessoa: centro já acrescentado.")
        return
    counts: Counter = Counter()
    replace_foreign_statue(details, counts)
    add_details(details, Projection(BOUNDS), counts)
    open_the_churchyard(details, counts)
    clear_vegetation(region / "vegetation", counts)
    add_lighthouse(region / "buildings", counts)
    add_cross(region / "buildings", counts)
    illustrative = [*metadata.get("illustrative", []), ILLUSTRATIVE]
    update_metadata(details / "metadata.json", counts, {
        "attribution": f"{metadata['attribution']}. {ATTRIBUTION}", "illustrative": illustrative,
    })
    print(f"joao_pessoa: {dict(counts)}")


if __name__ == "__main__":
    main()
