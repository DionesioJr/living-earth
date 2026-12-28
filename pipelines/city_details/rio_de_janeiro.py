# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2"]
# ///
import json
import math
import zlib

from build import rings_of, tile_box, tile_of, tiles_over
from geometry import Projection, area_of, polygons_of
from regions import DATA, REGIONS, output_path, source_folder
from rio_de_janeiro_shapes import arches, christ, cupola, museum, stadium
from shapely.geometry import LineString, Point
from shapely.ops import unary_union

CITY = "rio_de_janeiro"
PROMENADE_M = 9.0
WAVE_LENGTH_M = 9.0
WAVE_HEIGHT_M = 1.1
WAVE_PERIOD_M = 2.6
WAVE_WIDTH_M = 1.3
SIDE_M = 0.6
ROPEWAYS = (
    ((-43.166943, -22.955699), (-43.165085, -22.951703), (6.0, 10.0)),
    ((-43.163579, -22.951118), (-43.156597, -22.949530), (8.0, 8.0)),
)
SECTIONS = ("floors", "quays", "roses", "bridges", "objects", "edges", "crossings", "wires", "halls", "ropeways")
DOMES = (
    ("Cúpula do Theatro Municipal", [-43.176644, -22.908989], 8.0, 21.0, "#d9cfb8", "#6f9a82"),
    ("Cúpula da Candelária", [-43.177920, -22.900900], 8.0, 24.0, "#cfc9bb", "#d9d6cd"),
    ("Cúpula da Biblioteca Nacional", [-43.175427, -22.909688], 5.0, 22.0, "#d9cfb8", "#8fa39a"),
    ("Cúpula da Câmara Municipal", [-43.176665, -22.910087], 5.5, 20.0, "#d5cdbb", "#7e8085"),
)
ARCH_LINE = ((-43.179565, -22.911685), (-43.180346, -22.914369))
MUSEUM_AXIS = ((-43.180020, -22.895435), (-43.178710, -22.892667))
NOTE = (
    " Marcos do Rio (Cristo Redentor, Arcos da Lapa, Museu do Amanhã, Maracanã, ondas do calçadão de Copacabana e "
    "bondinho do Pão de Açúcar): formas ilustrativas descritas à mão, com posição do OpenStreetMap."
)


def read(path) -> dict:
    return json.loads(zlib.decompress(path.read_bytes()))


def bearing(first: tuple, second: tuple) -> float:
    east = (second[0] - first[0]) * math.cos(math.radians(first[1]))
    return math.degrees(math.atan2(east, second[1] - first[1])) % 360


def middle(first: tuple, second: tuple) -> list:
    return [round((first[0] + second[0]) / 2, 6), round((first[1] + second[1]) / 2, 6)]


def remarkable() -> dict:
    arch_length = 270.0
    return {
        "attribution": (
            "Marcos do Rio de Janeiro: formas ilustrativas descritas à mão; posição e contorno © colaboradores do "
            "OpenStreetMap (ODbL) e Overture Maps Foundation"
        ),
        "buildings": [
            {"name": "Cristo Redentor", "anchor": [-43.210459, -22.951917], "heading": 98.0, "base_m": 700.0,
             "replaces": [], "parts": christ()},
            *({"name": name, "anchor": anchor, "heading": 0.0, "base_m": 0.0, "replaces": [],
               "parts": cupola(radius, roof_m, drum, color)} for name, anchor, radius, roof_m, drum, color in DOMES),
            {"name": "Arcos da Lapa", "anchor": middle(*ARCH_LINE), "heading": round(bearing(*ARCH_LINE), 1),
             "base_m": 0.0, "replaces": ["e95ed32f-1bd9-48bb-ae40-362b4a6ee2a4"], "parts": arches(arch_length)},
            {"name": "Museu do Amanhã", "anchor": [-43.179395, -22.894052],
             "heading": round(bearing(*MUSEUM_AXIS), 1), "base_m": 1.0,
             "replaces": ["90ce9669-810c-417c-9caf-6c1265311e99"], "parts": museum()},
            {"name": "Maracanã", "anchor": [-43.230225, -22.912145], "heading": 108.0, "base_m": 0.0,
             "replaces": ["4353059e-63c1-455d-9f84-3ea96cc946d2", "da368ef8-2874-4594-bad8-7b31508ce88e"],
             "parts": stadium()},
        ],
    }


def sand_of(elements: list, projection):
    found = [area for element in elements
             if element.get("tags", {}).get("natural") in ("beach", "sand")
             and (area := area_of(element, projection)) is not None]
    return unary_union(found)


def atlantic(folder, projection) -> list:
    lines = []
    for path in folder.glob("*/*.bin"):
        for street in read(path)["streets"]:
            if street.get("name") != "Avenida Atlântica" or street["class"] in ("cycleway", "path", "pedestrian"):
                continue
            line = LineString([projection.metres(*point) for point in street["points"]])
            if line.length > 1:
                lines.append((line, (street.get("width") or 10.5) / 2))
    return lines


def station(line: LineString, along: float) -> tuple:
    first = line.interpolate(max(along - 1.0, 0.0))
    second = line.interpolate(min(along + 1.0, line.length))
    size = math.hypot(second.x - first.x, second.y - first.y) or 1.0
    spot = line.interpolate(along)
    return (spot.x, spot.y), (-(second.y - first.y) / size, (second.x - first.x) / size)


def seaward(line: LineString, half: float, sand, roads) -> tuple:
    middle_point, normal = station(line, line.length / 2)
    spots = [Point(middle_point[0] + normal[0] * side * 25, middle_point[1] + normal[1] * side * 25)
             for side in (1, -1)]
    side = 1 if spots[0].distance(sand) <= spots[1].distance(sand) else -1
    beyond = Point(middle_point[0] + normal[0] * side * (half + 6), middle_point[1] + normal[1] * side * (half + 6))
    inner = any(other is not line and other.distance(beyond) < 6 for other, _ in roads)
    near = Point(middle_point).distance(sand) < 90
    return side, near and not inner


def offset_points(line: LineString, side: int, offset, start: float) -> list:
    count = max(2, int(line.length / 0.9) + 1)
    points = []
    for step in range(count + 1):
        along = line.length * step / count
        spot, normal = station(line, along)
        distance = offset(start + along)
        points.append((spot[0] + normal[0] * side * distance, spot[1] + normal[1] * side * distance))
    return points


def promenade(folder, elements: list, projection) -> tuple:
    sand = sand_of(elements, projection)
    roads = atlantic(folder, projection)
    bands, waves, walked, length = [], [], 0.0, 0.0
    for line, half in sorted(roads, key=lambda item: item[0].coords[0]):
        side, kept = seaward(line, half, sand, roads)
        if not kept:
            continue
        near = offset_points(line, side, lambda _: half + SIDE_M, walked)
        far = offset_points(line, side, lambda _: half + SIDE_M + PROMENADE_M, walked)
        band = LineString(near + far[::-1] + near[:1])
        bands.append(band.convex_hull if len(near) < 4 else unary_union(
            [LineString(near).buffer(0.01), LineString(far).buffer(0.01)]).convex_hull.intersection(
            LineString(offset_points(line, side, lambda _: half + SIDE_M + PROMENADE_M / 2, walked))
            .buffer(PROMENADE_M / 2, cap_style="flat")))
        for row in range(int(PROMENADE_M / WAVE_PERIOD_M)):
            base = half + SIDE_M + 1.3 + row * WAVE_PERIOD_M
            curve = offset_points(line, side, lambda s: base + WAVE_HEIGHT_M * math.sin(math.tau * s / WAVE_LENGTH_M),
                                  walked)
            waves.append(LineString(curve).buffer(WAVE_WIDTH_M / 2, cap_style="flat", quad_segs=2))
        walked += line.length
        length += line.length
    band = unary_union(bands).buffer(0)
    black = unary_union(waves).intersection(band)
    return band, black, band.difference(black), length


def add_floor(tiles: dict, projection, kind: str, area) -> None:
    if area.is_empty:
        return
    for tile in tiles_over(area, projection):
        for polygon in polygons_of(area.intersection(tile_box(tile, projection))):
            polygon = polygon.simplify(0.06)
            if polygon.geom_type == "Polygon" and polygon.area > 0.4:
                tiles[tile]["floors"].append({"kind": kind, "order": 0, "rings": rings_of(polygon, projection)})


def main() -> None:
    projection = Projection(REGIONS[CITY])
    output, source = output_path(CITY), source_folder(CITY)
    elements = json.loads((source / "osm.json").read_text(encoding="utf-8"))["elements"]
    tiles = {}
    for path in output.glob("*/*.bin"):
        tiles[int(path.parent.name), int(path.stem)] = read(path)
    beaches = json.loads((DATA / f"source/ground_cover/openstreetmap_{CITY}.json").read_text(encoding="utf-8"))
    band, black, white, length = promenade(DATA / "regions" / CITY / "streets", beaches["elements"], projection)
    ropes = [{"line": [list(first), list(second)], "heights_m": list(heights)} for first, second, heights in ROPEWAYS]
    wanted = set(tiles_over(band, projection)) | {tile_of(rope["line"][0]) for rope in ropes}
    for tile in wanted:
        tiles.setdefault(tile, {})
    for tile, content in tiles.items():
        for section in SECTIONS:
            content.setdefault(section, [])
        content["ropeways"] = [rope for rope in ropes if tile_of(rope["line"][0]) == tile]
        if tile in wanted and band.intersects(tile_box(tile, projection)):
            floors, content["floors"] = content["floors"], []
            for floor in floors:
                points = [[projection.metres(*p) for p in ring] for ring in floor["rings"]]
                shape = LineString(points[0] + points[0][:1])
                if not band.intersects(shape):
                    content["floors"].append(floor)
    add_floor(tiles, projection, "portuguese_plain", white)
    add_floor(tiles, projection, "walk_asphalt", black)
    for (x, y), content in tiles.items():
        (output / str(x)).mkdir(exist_ok=True)
        data = zlib.compress(json.dumps(content, ensure_ascii=False, separators=(",", ":")).encode(), 9)
        (output / str(x) / f"{y}.bin").write_bytes(data)
    metadata_path = output / "metadata.json"
    metadata = json.loads(metadata_path.read_text(encoding="utf-8"))
    metadata["attribution"] = metadata["attribution"].replace(NOTE, "") + NOTE
    metadata["counts"] |= {"promenade_m": round(length), "ropeway": len(ropes)}
    metadata["illustrative"] = [item for item in metadata["illustrative"] if "marcos do Rio" not in item]
    metadata["illustrative"].append("marcos do Rio: formas, cores, ondas do calçadão e alturas do bondinho")
    metadata_path.write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    folder = DATA / "regions" / CITY / "remarkable_buildings"
    folder.mkdir(parents=True, exist_ok=True)
    document = remarkable()
    target = folder / "buildings.json"
    target.write_text(json.dumps(document, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    print(f"{CITY}: calçadão {length:.0f} m, {len(document['buildings'])} marcos, "
          f"{target.stat().st_size / 1e3:.0f} kB")


if __name__ == "__main__":
    main()
