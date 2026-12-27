# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2"]
# ///
import argparse
import json
import math
import zlib

from geometry import Projection, area_of, polygons_of
from regions import DATA, REGIONS, source_folder
from shapely import STRtree
from shapely.geometry import Point, Polygon, box
from shapely.ops import unary_union
from street_index import beside, read_streets

LIT_CLASSES = {"residential", "living_street", "unclassified", "tertiary", "secondary", "primary", "pedestrian"}
POST_SPACING_M = 32.0
HOUSE_REACH_M = 22.0
MAPPED_REACH_M = 30.0
KERB_GAP_M = 0.4
BUILT_MARGIN_M = 6.0
BUILT_TOLERANCE_M = 2.5
SMALLEST_WATER_M2 = 20.0
POST_COLUMNS = ("id_ponto", "endereco", "bairro", "localizaca", "barrament0", "sequencia", "longitude", "latitude",
                "tipo_lampa", "tipo_lumin", "tipo_de_po", "potencia", "qtde")
EMPTY_TABLES = {
    "gyms_city.csv": ("longitude", "latitude"),
    "gyms_recife.csv": ("longitude", "latitude"),
    "recycling_points.csv": ("longitude", "latitude", "observacao"),
    "traffic_cameras.csv": ("longitude", "latitude"),
}
EMPTY_COLLECTIONS = ("listed_trees.geojson", "bike_racks.geojson", "preservation_zones.geojson")


def feature(geometry, properties: dict, projection: Projection) -> dict:
    parts = []
    for polygon in polygons_of(geometry):
        rings = [polygon.exterior, *polygon.interiors]
        parts.append([[projection.degrees(point) for point in ring.coords] for ring in rings])
    return {"type": "Feature", "properties": properties, "geometry": {"type": "MultiPolygon", "coordinates": parts}}


def collection(features: list) -> str:
    return json.dumps({"type": "FeatureCollection", "features": features}, separators=(",", ":"))


def elements_of(path) -> list:
    return json.loads(path.read_text(encoding="utf-8"))["elements"]


def footprints(folder, projection: Projection, frame) -> STRtree:
    shapes = []
    for path in folder.glob("*/*.bin"):
        for building in json.loads(zlib.decompress(path.read_bytes()))["buildings"]:
            shape = Polygon([projection.metres(*point[:2]) for point in building["rings"][0]])
            if shape.intersects(frame):
                shapes.append(shape)
    return STRtree(shapes)


def land_cover(elements: list, houses: STRtree, projection: Projection, frame) -> list:
    grown = [shape.buffer(BUILT_MARGIN_M, join_style="mitre", mitre_limit=2.0) for shape in houses.geometries]
    built = unary_union(grown).simplify(BUILT_TOLERANCE_M).intersection(frame)
    water = unary_union([area for element in elements if element.get("tags", {}).get("natural") == "water"
                         and (area := area_of(element, projection)) is not None
                         and area.area >= SMALLEST_WATER_M2]).intersection(frame)
    return [feature(geometry, {"classe01": kind}, projection)
            for kind, geometry in (("construida", built), ("agua", water)) if not geometry.is_empty]


def squares(elements: list, projection: Projection) -> list:
    found = []
    for element in elements:
        tags = element.get("tags", {})
        is_square = tags.get("place") == "square" or tags.get("leisure") == "park"
        if is_square and tags.get("access") != "private" and (area := area_of(element, projection)) is not None:
            found.append(feature(area, {"name": tags.get("name", "")}, projection))
    return found


def estimated_posts(streets: list, houses: STRtree, mapped: list, frame) -> list[dict]:
    lamps = STRtree([Point(point) for point in mapped]) if mapped else None
    rows = []
    for number, street in enumerate(sorted(streets, key=lambda item: item.id)):
        if street.kind not in LIT_CLASSES or street.bridge:
            continue
        offset = street.half + KERB_GAP_M
        for order in range(int(street.line.length / POST_SPACING_M) + 1):
            along = min(order * POST_SPACING_M + POST_SPACING_M / 4, street.line.length)
            point = beside(street.line, along, offset)
            spot = Point(point)
            if not frame.contains(spot) or not len(houses.query(spot, predicate="dwithin", distance=HOUSE_REACH_M)):
                continue
            if lamps is not None and len(lamps.query(spot, predicate="dwithin", distance=MAPPED_REACH_M)):
                continue
            rows.append({"point": point, "address": street.name, "circuit": str(number), "order": order})
    return rows


def lighting(rows: list[dict], projection: Projection) -> str:
    lines = [";".join(POST_COLUMNS)]
    for index, row in enumerate(rows):
        longitude, latitude = projection.degrees(row["point"])
        values = (str(index), row["address"].replace(";", " "), "", "Via", row["circuit"], str(row["order"]),
                  str(longitude), str(latitude), "LED", "LUMINARIA LED", "POSTE DE CONCRETO", "100", "1")
        lines.append(";".join(values))
    return "\n".join(lines) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description="Monta, de fontes abertas, o que só o Recife tem pronto no portal.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    bounds, source = REGIONS[region], source_folder(region)
    projection = Projection(bounds)
    frame = box(*projection.metres(*bounds[:2]), *projection.metres(*bounds[2:]))
    elements = elements_of(source / "osm.json")
    houses = footprints(DATA / "regions" / region / "buildings", projection, frame)
    streets = read_streets(DATA / "regions" / region / "streets", bounds, projection)
    mapped = [projection.metres(node["lon"], node["lat"]) for node in elements
              if node["type"] == "node" and node.get("tags", {}).get("highway") == "street_lamp"]
    posts = [{"point": point, "address": "", "circuit": "osm", "order": index} for index, point in enumerate(mapped)]
    estimated = estimated_posts(streets, houses, mapped, frame)
    files = {
        "landcover.geojson": collection(land_cover(elements, houses, projection, frame)),
        "squares.geojson": collection(squares(elements_of(source / "osm_squares.json"), projection)),
        "lighting.csv": lighting(posts + estimated, projection),
    }
    files |= {name: ";".join(columns) + "\n" for name, columns in EMPTY_TABLES.items()}
    files |= {name: collection([]) for name in EMPTY_COLLECTIONS}
    for name, content in files.items():
        (source / name).write_text(content, encoding="utf-8")
    counts = {"mapped_lamps": len(mapped), "estimated_lamps": len(estimated)}
    (source / "estimates.json").write_text(json.dumps(counts), encoding="utf-8")
    print(f"{region}: {counts}, {math.floor(frame.area / 1e6)} km2 de centro")


if __name__ == "__main__":
    main()
