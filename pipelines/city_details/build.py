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
from courts import courts_of
from floors import build_floors
from geometry import Projection, area_of, lines_of, polygons_of
from halls import halls_of
from objects import build_objects
from pavements import (
    Carriageways,
    blocks,
    painted_kerbs,
    planters,
    rail_floors,
    read_centre,
    stone_floors,
    walk_floors,
)
from quay_levels import share_quays
from quays import build_quays, stairs_of
from regions import DATA, REGIONS, detail_frame, output_path, source_folder
from shapely.geometry import Point, box
from shapely.ops import unary_union
from square_objects import square_objects
from squares import MARCO_ZERO_CLEARANCE_M, Cover, Squares, edges_of, floors_of, segments_of
from street_furniture import CITY_BOUNDS, stored_at
from street_index import read_streets

LEVEL = 14
TILE_DEGREES = 180 / 2**LEVEL
SMALLEST_AREA_M2 = 1.0
HIDDEN_UNDER_ROSE_M = 0.15
SAME_BIN_M = 2.0
THIN_KINDS = {"paint", "rail"}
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


def add_squares(tiles, counts, source, projection, frame, marco, roads) -> tuple[list, list]:
    answer = json.loads((source / "osm_squares.json").read_text(encoding="utf-8"))
    elements = answer["elements"]
    city = json.loads((source / "squares.geojson").read_text(encoding="utf-8"))
    squares = Squares(city, elements, projection)
    keep_out = marco.buffer(MARCO_ZERO_CLEARANCE_M)
    cover = Cover(source / "landcover.geojson", projection)
    floors, water, paved = floors_of(squares, cover, elements, projection, keep_out, frame)
    for kind, area in floors:
        add_floor(tiles, counts, projection, kind, 0, area, roads)
    paint, court_objects = courts_of(elements, projection, squares)
    add_floor(tiles, counts, projection, "paint", 0, unary_union(paint).difference(keep_out), roads)
    for kind, line in edges_of(squares, elements, projection, water, paved, keep_out):
        for first, second in segments_of(line):
            ends = [projection.degrees(first), projection.degrees(second)]
            tiles[tile_of(ends[0])]["edges"].append({"kind": kind, "line": ends})
            counts[f"{kind}_m"] += math.dist(first, second)
    counts["squares"] = len(squares.parts)
    objects = square_objects(squares, elements, source, projection, keep_out, frame)
    west, south, east, north = squares.area.bounds
    return objects + court_objects, [*projection.degrees((west, south)), *projection.degrees((east, north))]


def add_floor(tiles, counts, projection, kind, order, area, roads) -> None:
    if area.is_empty:
        return
    for tile in tiles_over(area, projection):
        for polygon in polygons_of(roads.cut(kind, area.intersection(tile_box(tile, projection)))):
            if polygon.area < SMALLEST_AREA_M2 and kind not in THIN_KINDS:
                continue
            polygon = polygon.simplify(0.02 if kind in THIN_KINDS else 0.15)
            if polygon.geom_type == "Polygon" and not polygon.is_empty:
                tiles[tile]["floors"].append({"kind": kind, "order": order, "rings": rings_of(polygon, projection)})
                counts[kind] += 1


def without_doubles(added: list, present: list) -> list:
    bins = [item["point"] for item in present if item["kind"] == "waste_bin"]
    return [item for item in added if item["kind"] != "waste_bin"
            or all(math.dist(item["point"], point) >= SAME_BIN_M for point in bins)]


def add_street_lines(tiles, counts, projection, furniture: dict) -> None:
    for crossing in furniture["crossings"]:
        point = projection.degrees(crossing["point"])
        tiles[tile_of(point)]["crossings"].append({**crossing, "point": point})
        counts["crossing"] += 1
    for first, second in furniture["wires"]:
        ends = [projection.degrees(first), projection.degrees(second)]
        tiles[tile_of(ends[0])]["wires"].append(ends)
        counts["wire_span"] += 1


def inland_metadata(source) -> dict:
    estimates = json.loads((source / "estimates.json").read_text(encoding="utf-8"))
    return {
        "source": "OpenStreetMap (Overpass API); área construída pelos contornos dos prédios da região",
        "attribution": "© colaboradores do OpenStreetMap",
        "lamps": estimates,
        "illustrative": [
            f"{estimates['estimated_lamps']} postes e seus fios estimados ao longo das ruas com casas, sem fonte; "
            f"{estimates['mapped_lamps']} postes vêm do OpenStreetMap",
            "alturas de pontes, pilares, postes e monumentos, desenho das placas e das faixas",
            "modelos e tamanhos de brinquedos, coretos, grades e traves; marcação das quadras no padrão do esporte",
        ],
    }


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
    city_bounds = detail_frame(region, CITY_BOUNDS)
    streets = read_streets(DATA / "regions" / region / "streets", city_bounds, projection)
    centre = read_centre(source)
    roads = Carriageways(streets)
    dry = frame.difference(water)
    floors += stone_floors(streets, dry) + walk_floors(streets, dry)
    floors += rail_floors(centre, streets, paved, projection)
    bridges = build_bridges(elements, water, projection)
    decks = unary_union([bridge["outline"] for bridge in bridges])

    tiles = defaultdict(
        lambda: {"floors": [], "quays": [], "roses": [], "bridges": [], "objects": [], "edges": [],
                 "crossings": [], "wires": [], "halls": []})
    counts = Counter()
    for kind, order, area in floors:
        add_floor(tiles, counts, projection, kind, order, area.difference(decks.buffer(-0.5)), roads)
    quays = build_quays(land, water, paved, frame)
    for quay in quays:
        for line in lines_of(quay.difference(decks)):
            points = [projection.degrees(p) for p in line.coords]
            for first, second in itertools.pairwise(points):
                tiles[tile_of(first)]["quays"].append([first, second])
            counts["quay_m"] += round(line.length)
    for line in painted_kerbs(streets, dry):
        for first, second in itertools.pairwise(line.coords):
            ends = [projection.degrees(first), projection.degrees(second)]
            tiles[tile_of(ends[0])]["edges"].append({"kind": "painted_kerb", "line": ends})
    for hall in halls_of(DATA / "regions" / region / "buildings", projection) if region == "recife" else []:
        tiles[tile_of(hall["corners"][0])]["halls"].append(hall)
        counts["hall"] += 1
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
    objects = build_objects(elements, projection, frame)
    objects += stairs_of(elements, quays, water, projection)
    replaced = []
    centre_count = len(objects)
    marco = unary_union([area for kind, _, area in floors if kind == "marco_zero"])
    extra, square_bounds = add_squares(tiles, counts, source, projection, frame, marco, roads)
    objects += extra
    if not stored_at(source).exists():
        raise SystemExit("Falta o mobiliário de rua: rode as etapas de street_furniture.py antes.")
    furniture = json.loads(stored_at(source).read_text(encoding="utf-8"))
    objects += without_doubles(furniture["objects"], objects)
    objects += blocks(centre, projection) + planters(centre, streets, projection)
    add_street_lines(tiles, counts, projection, furniture)
    for index, item in enumerate(objects):
        item["point"] = projection.degrees(item["point"])
        tiles[tile_of(item["point"])]["objects"].append(item)
        counts[item["kind"]] += 1
        if item["kind"] in REPLACING and index < centre_count:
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
    share_quays(tiles)
    for (x, y), content in tiles.items():
        (output / str(x)).mkdir(exist_ok=True)
        compressed = zlib.compress(json.dumps(content, ensure_ascii=False, separators=(",", ":")).encode(), 9)
        (output / str(x) / f"{y}.bin").write_bytes(compressed)
        size += len(compressed)
    heritage = json.dumps({"replaced": replaced, "zones": zones}, separators=(",", ":"))
    (output / "heritage.json").write_text(heritage, encoding="utf-8")
    recife_metadata = {
        "source": "OpenStreetMap (Overpass API) e Portal de Dados Abertos do Recife",
        "attribution": "© colaboradores do OpenStreetMap. Prefeitura do Recife: Iluminação Pública 2025 e "
        "Cobertura da Terra, Zonas de Patrimônio Histórico, Parques e Praças, Árvores Tombadas, Academias, Semáforos, Paraciclos, "
        "Pontos de Coleta e Equipamentos de Fiscalização de Trânsito (ODbL)."
        " Fonte do Entroncamento desenhada a partir de fotos de Laís Castro (CC BY-SA 2.0), A. Júnior e"
        " Abdias Jr (CC BY 2.0), no Wikimedia Commons."
        " Rosa dos Ventos medida em fotos de Portal da Copa/ME e Juniorpetjua (CC BY 3.0 br) e Junancy B Wanderley Jr"
        " (CC BY-SA 4.0); placa do Marco Zero a partir de fotos de Karlavidal (CC BY-SA 3.0). Centro de Artesanato e"
        " calçada da Marquês de Olinda a partir de fotos de Joelkaula e Leonaardog (CC BY-SA 4.0), Portal da Copa/ME"
        " e Wilfredo Rodríguez (CC0 e CC BY-SA 4.0). Letras: Pinyon Script, PT Serif e Poppins (SIL OFL 1.1)."
        " Calçamento e vasos do centro antigo desenhados a partir de fotos de Abdias Jr e Lucíola Correia (CC BY 2.0),"
        " Marcos Elias de Oliveira Júnior (CC0) e Antoine Guillas (CC BY-SA 4.0)",
        "license": "ODbL-1.0",
        "data_timestamp": answer["osm3s"]["timestamp_osm_base"],
        "generated": date.today().isoformat(),
        "level": LEVEL,
        "encoding": "zlib-json",
        "bounds": [min(city_bounds[0], square_bounds[0]), min(city_bounds[1], square_bounds[1]),
                   max(city_bounds[2], square_bounds[2]), max(city_bounds[3], square_bounds[3])],
        "counts": {kind: round(value) for kind, value in sorted(counts.items())},
        "illustrative": ["alturas de pontes, pilares, postes, monumentos e cais", "desenho da Rosa dos Ventos",
                         "posição dos postes na calçada, fios entre postes, desenho das placas e das faixas",
                         "modelos e tamanhos de brinquedos, aparelhos de ginástica, coretos, grades, traves e baobás",
                         "marcação das quadras no padrão do esporte",
                         "desenho das calçadas de pedra portuguesa, formato dos blocos de pedra e vasos com palmeiras"],
    }
    metadata = recife_metadata if region == "recife" else recife_metadata | inland_metadata(source)
    (output / "metadata.json").write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"{region}: {len(tiles)} blocos, {size / 1e6:.2f} MB, {metadata['counts']}")
    print("pontes:", sorted({bridge["name"] for bridge in bridges if bridge["name"]}))


if __name__ == "__main__":
    main()
