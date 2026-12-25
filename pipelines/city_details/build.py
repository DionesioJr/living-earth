# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2"]
# ///
import argparse
import itertools
import json
import math
import zlib
from collections import Counter, defaultdict
from datetime import date

from bridges import build_bridges
from floors import build_floors
from geometry import Projection, area_of, lines_of, polygons_of
from objects import build_objects
from quays import build_quays, stairs_of
from regions import REGIONS, output_path, source_folder
from shapely.geometry import Point, box
from shapely.ops import unary_union

LEVEL = 14
TILE_DEGREES = 180 / 2**LEVEL
SMALLEST_AREA_M2 = 1.0
HIDDEN_UNDER_ROSE_M = 0.15
WATER_CLASS = "agua"
BUILT_CLASS = "construida"
REPLACING = {"rio_branco", "crystal_column", "statue", "bust", "monument", "obelisk", "crab"}


def tile_of(point: list) -> tuple[int, int]:
    return math.floor((point[0] + 180) / TILE_DEGREES), math.floor((90 - point[1]) / TILE_DEGREES)


def tile_box(tile: tuple[int, int], projection: Projection):
    x, y = tile
    west, north = x * TILE_DEGREES - 180, 90 - y * TILE_DEGREES
    return box(*projection.metres(west, north - TILE_DEGREES), *projection.metres(west + TILE_DEGREES, north))


def tiles_over(geometry, projection: Projection):
    west, south, east, north = geometry.bounds
    first, last = tile_of(projection.degrees((west, north))), tile_of(projection.degrees((east, south)))
    for x in range(first[0], last[0] + 1):
        for y in range(first[1], last[1] + 1):
            yield x, y


def land_cover(path, projection, frame):
    west_south_east_north = frame.bounds
    classes = defaultdict(list)
    for feature in json.loads(path.read_text(encoding="utf-8"))["features"]:
        kind = feature["properties"]["classe01"]
        if kind not in (WATER_CLASS, BUILT_CLASS) or not feature["geometry"]:
            continue
        area = projection.geojson(feature["geometry"])
        if area.intersects(frame):
            classes[kind].append(area.intersection(box(*west_south_east_north)))
    return unary_union(classes[BUILT_CLASS]), unary_union(classes[WATER_CLASS])


def rings_of(polygon, projection) -> list:
    return [[projection.degrees(p) for p in ring.coords[:-1]] for ring in (polygon.exterior, *polygon.interiors)]


def roses_of(elements, projection) -> list:
    for element in elements:
        if element.get("tags", {}).get("name") == "Rosa dos Ventos" and (area := area_of(element, projection)):
            centre = area.centroid
            yield {"center": projection.degrees((centre.x, centre.y)),
                   "radius_m": round(math.sqrt(area.area / math.pi), 2)}


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera os blocos do centro da cidade em detalhe.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    bounds, source, output = REGIONS[region], source_folder(region), output_path(region)
    projection = Projection(bounds)
    frame = box(*projection.metres(*bounds[:2]), *projection.metres(*bounds[2:]))
    answer = json.loads((source / "osm.json").read_text(encoding="utf-8"))
    elements = answer["elements"]
    land, water = land_cover(source / "landcover.geojson", projection, frame)
    floors = build_floors(elements, land, water, projection, bounds)
    roses = list(roses_of(elements, projection))
    for rose in roses:
        disc = Point(projection.metres(*rose["center"])).buffer(rose["radius_m"] - HIDDEN_UNDER_ROSE_M, 48)
        floors = [(kind, order, area.difference(disc)) for kind, order, area in floors]
    paved = unary_union([area for kind, _, area in floors if kind in ("plaza", "marco_zero")])
    bridges = build_bridges(elements, water, projection)
    decks = unary_union([bridge["outline"] for bridge in bridges])

    tiles = defaultdict(lambda: {"floors": [], "quays": [], "roses": [], "bridges": [], "objects": []})
    counts = Counter()
    for kind, order, area in floors:
        area = area.difference(decks.buffer(-0.5))
        if area.is_empty:
            continue
        for tile in tiles_over(area, projection):
            for polygon in polygons_of(area.intersection(tile_box(tile, projection))):
                if polygon.area < SMALLEST_AREA_M2:
                    continue
                polygon = polygon.simplify(0.15)
                if polygon.geom_type == "Polygon" and not polygon.is_empty:
                    tiles[tile]["floors"].append({"kind": kind, "order": order, "rings": rings_of(polygon, projection)})
                    counts[kind] += 1
    quays = build_quays(land, water, paved, frame)
    for quay in quays:
        for line in lines_of(quay.difference(decks)):
            points = [projection.degrees(p) for p in line.coords]
            for first, second in itertools.pairwise(points):
                tiles[tile_of(first)]["quays"].append([first, second])
            counts["quay_m"] += round(line.length)
    for rose in roses:
        tiles[tile_of(rose["center"])]["roses"].append(rose)
        counts["rose"] += 1
    for bridge in bridges:
        entry = {
            "home": True,
            "name": bridge["name"], "style": bridge["style"],
            "rings": rings_of(bridge["outline"], projection),
            "axis": [projection.degrees(p) for p in bridge["axis"]],
            "piers": [{**pier, "point": projection.degrees(pier["point"])} for pier in bridge["piers"]],
        }
        home = tile_of(entry["axis"][0])
        tiles[home]["bridges"].append(entry)
        for tile in tiles_over(bridge["outline"], projection):
            if tile != home and tile_box(tile, projection).intersects(bridge["outline"]):
                tiles[tile]["bridges"].append({**entry, "home": False})
        counts["bridges"] += 1
    objects = build_objects(elements, source / "lighting.csv", projection, frame)
    objects += stairs_of(elements, quays, water, projection)
    replaced = []
    for item in objects:
        item["point"] = projection.degrees(item["point"])
        tiles[tile_of(item["point"])]["objects"].append(item)
        counts[item["kind"]] += 1
        if item["kind"] in REPLACING:
            replaced.append(item["point"])
    zones = []
    for feature in json.loads((source / "preservation_zones.geojson").read_text(encoding="utf-8"))["features"]:
        area = projection.geojson(feature["geometry"])
        for polygon in polygons_of(area.intersection(frame).simplify(0.5)):
            zones.append(rings_of(polygon, projection)[0])

    output.mkdir(parents=True, exist_ok=True)
    (output / "metadata.json").unlink(missing_ok=True)
    for path in output.glob("*/*.bin"):
        path.unlink()
    size = 0
    for (x, y), content in tiles.items():
        (output / str(x)).mkdir(exist_ok=True)
        compressed = zlib.compress(json.dumps(content, ensure_ascii=False, separators=(",", ":")).encode(), 9)
        (output / str(x) / f"{y}.bin").write_bytes(compressed)
        size += len(compressed)
    heritage = json.dumps({"replaced": replaced, "zones": zones}, separators=(",", ":"))
    (output / "heritage.json").write_text(heritage, encoding="utf-8")
    metadata = {
        "source": "OpenStreetMap (Overpass API) e Portal de Dados Abertos do Recife",
        "attribution": "© colaboradores do OpenStreetMap. Prefeitura do Recife: Iluminação Pública 2025 e "
        "Cobertura da Terra e Zonas de Patrimônio Histórico (ODbL)."
        " Rosa dos Ventos adaptada de foto de Portal da Copa/ME e Juniorpetjua (CC BY 3.0 br)",
        "license": "ODbL-1.0",
        "data_timestamp": answer["osm3s"]["timestamp_osm_base"],
        "generated": date.today().isoformat(),
        "level": LEVEL,
        "encoding": "zlib-json",
        "bounds": bounds,
        "counts": dict(sorted(counts.items())),
        "illustrative": ["alturas de pontes, pilares, postes, monumentos e cais", "desenho da Rosa dos Ventos"],
    }
    (output / "metadata.json").write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"{region}: {len(tiles)} blocos, {size / 1e6:.2f} MB, {dict(sorted(counts.items()))}")
    print("pontes:", sorted({bridge["name"] for bridge in bridges if bridge["name"]}))


if __name__ == "__main__":
    main()
