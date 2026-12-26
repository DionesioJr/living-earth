import json
import re

from geometry import area_of, lines_of, polygons_of
from shapely.geometry import LineString
from shapely.ops import unary_union
from shapely.prepared import prep
from shapely.strtree import STRtree
from shapely.validation import make_valid

EXTRA_NAME = re.compile(r"^(Praça|Pracinha|Parque|Largo|Pátio|Academia da Cidade)", re.IGNORECASE)
EXTRA_SKIPPED = re.compile(r"Shopping|Shooping|Suítes|Carrefour|RioMar|Imperial", re.IGNORECASE)
COVERED_SHARE = 0.3
LARGEST_DRAWN_WATER_M2 = 20_000.0
MARCO_ZERO_CLEARANCE_M = 6.0
WALK_WIDTH_M = {"footway": 2.0, "path": 1.6, "pedestrian": 4.0, "steps": 2.0, "cycleway": 2.2, "track": 3.0}
SURFACES = {
    "asphalt": "walk_asphalt", "concrete": "walk_concrete", "paved": "walk_concrete",
    "concrete:plates": "walk_concrete", "paving_stones": "walk_pavers", "sett": "walk_stone",
    "cobblestone": "walk_stone", "unhewn_cobblestone": "walk_stone", "rock": "walk_stone",
    "stone": "walk_stone", "sand": "sand", "compacted": "walk_gravel", "fine_gravel": "walk_gravel",
    "gravel": "walk_gravel", "dirt": "earth", "earth": "earth", "ground": "earth", "unpaved": "earth",
    "wood": "deck", "rubber": "rubber", "tartan": "rubber", "grass": "lawn",
}
FENCE_REACH_M = 3.0
FENCE_SHARE = 0.6
KERB_GAP_M = 0.1
EDGE_PIECE_M = 6.0


class Squares:
    def __init__(self, city: list, elements: list, projection):
        self.parts = [area for feature in city["features"]
                      for area in polygons_of(projection.geojson(feature["geometry"]))]
        known = unary_union(self.parts)
        for element in elements:
            tags = element.get("tags", {})
            if tags.get("leisure") != "park" and tags.get("place") != "square":
                continue
            name = tags.get("name", "")
            if not EXTRA_NAME.search(name) or EXTRA_SKIPPED.search(name) or tags.get("access") == "private":
                continue
            area = area_of(element, projection)
            if area is not None and area.intersection(known).area < COVERED_SHARE * area.area:
                self.parts += list(polygons_of(area))
        self.area = make_valid(unary_union(self.parts))
        self.prepared = prep(self.area)

    def near(self, metres: float):
        return make_valid(self.area.buffer(metres, 4))


class Cover:
    def __init__(self, path, projection):
        features = [f for f in json.loads(path.read_text(encoding="utf-8"))["features"] if f["geometry"]]
        self.areas = [projection.geojson(f["geometry"]) for f in features]
        self.kinds = [f["properties"]["classe01"] for f in features]
        self.tree = STRtree(self.areas)

    def within(self, square, kind: str):
        found = [self.areas[i].intersection(square) for i in self.tree.query(square, predicate="intersects")
                 if self.kinds[i] == kind]
        return unary_union(found)


def path_of(element: dict, projection) -> list:
    return projection.path(element.get("geometry", []))


def walk_of(element: dict, projection):
    tags = element.get("tags", {})
    highway = tags.get("highway") or ("track" if tags.get("leisure") == "track" else None)
    if highway not in WALK_WIDTH_M or tags.get("tunnel") or tags.get("indoor") == "yes":
        return None
    if tags.get("footway") in ("crossing", "sidewalk_crossing") or tags.get("bridge") == "yes":
        return None
    kind = SURFACES.get(tags.get("surface"), "walk_asphalt" if highway == "cycleway" else "walk_concrete")
    if tags.get("area") == "yes":
        area = area_of(element, projection)
    else:
        path = path_of(element, projection)
        if len(path) < 2:
            return None
        try:
            width = min(max(float(tags.get("width", "").replace(",", ".")), 0.6), 12.0)
        except ValueError:
            width = WALK_WIDTH_M[highway]
        area = LineString(path).buffer(width / 2, cap_style="round", join_style="round", quad_segs=2)
    return None if area is None else (kind, area)


def surfaces_of(elements: list, projection):
    found = {"water": [], "lawn": [], "bed": [], "sand": [], "rubber": [], "court": [], "court_sand": [],
             "court_grass": [], "deck": []}
    walks = []
    for element in elements:
        if element["type"] == "node":
            continue
        tags = element.get("tags", {})
        leisure, surface = tags.get("leisure"), tags.get("surface")
        if walk := walk_of(element, projection):
            walks.append(walk)
            continue
        kind = None
        if tags.get("natural") == "water":
            kind = "water"
        elif tags.get("landuse") == "flowerbed":
            kind = "bed"
        elif tags.get("landuse") == "grass" or leisure == "garden" or tags.get("natural") == "grassland":
            kind = "lawn"
        elif tags.get("natural") == "sand":
            kind = "sand"
        elif leisure == "playground":
            kind = "rubber" if surface in ("rubber", "tartan") else "sand" if surface == "sand" else None
        elif leisure == "pitch":
            kind = ("court_sand" if surface in ("sand", "dirt", "ground", "earth") else
                    "court_grass" if surface in ("grass", "artificial_turf") else "court")
        elif tags.get("man_made") == "pier":
            kind = "deck"
        if kind and (area := area_of(element, projection)) is not None:
            if kind == "water" and area.area > LARGEST_DRAWN_WATER_M2:
                continue
            found[kind].append(area)
    return found, walks


def floors_of(squares: Squares, cover: Cover, elements: list, projection, keep_out, centre) -> tuple:
    found, walks = surfaces_of(elements, projection)
    inside = make_valid(squares.near(0.5).difference(keep_out))
    merged = {kind: make_valid(unary_union(areas)).intersection(inside) for kind, areas in found.items()}
    by_surface = {}
    for kind, area in walks:
        by_surface.setdefault(kind, []).append(area)
    paths = {kind: make_valid(unary_union(areas)).intersection(inside) for kind, areas in by_surface.items()}
    paved = make_valid(unary_union(list(paths.values())))
    floors = []
    taken = merged["water"]
    floors.append(("water", merged["water"]))
    for kind in ("court", "court_sand", "court_grass", "rubber", "deck"):
        area = merged[kind].difference(taken)
        floors.append((kind, area))
        taken = taken.union(area)
    for kind, area in sorted(paths.items()):
        area = area.difference(taken)
        floors.append((kind, area.difference(centre)))
        taken = taken.union(area)
    for kind in ("sand", "bed", "lawn"):
        area = merged[kind].difference(taken)
        floors.append((kind, area))
        taken = taken.union(area)
    lawn, earth = [], []
    for part in squares.parts:
        whole = part.difference(keep_out)
        if whole.is_empty:
            continue
        inner = whole.buffer(-0.3)
        lawn.append(cover.within(inner, "fv"))
        earth.append(cover.within(inner, "areasemcob"))
    for kind, areas in (("lawn", lawn), ("earth", earth)):
        area = make_valid(unary_union(areas)).difference(taken)
        floors.append((kind, area))
        taken = taken.union(area)
    return floors, merged["water"], paved


def segments_of(line):
    for part in lines_of(line):
        length = part.length
        if length < 0.3:
            continue
        pieces = list(part.simplify(0.25).coords)
        for first, second in zip(pieces, pieces[1:]):
            span = LineString([first, second])
            count = max(int(span.length // EDGE_PIECE_M) + 1, 1)
            points = [span.interpolate(i / count, normalized=True).coords[0] for i in range(count + 1)]
            yield from zip(points, points[1:])


def barriers_of(squares: Squares, elements: list, projection, keep_out):
    reach = prep(squares.near(FENCE_REACH_M))
    wide = squares.near(FENCE_REACH_M)
    for element in elements:
        tags = element.get("tags", {})
        kind = {"fence": "fence", "wall": "wall", "retaining_wall": "wall"}.get(tags.get("barrier"))
        if kind is None or element["type"] != "way":
            continue
        path = path_of(element, projection)
        if len(path) < 2:
            continue
        line = LineString(path)
        if not reach.intersects(line) or line.intersection(wide).length < FENCE_SHARE * line.length:
            continue
        yield kind, line.difference(keep_out)


def edges_of(squares: Squares, elements: list, projection, water, paved, keep_out):
    openings = paved.buffer(KERB_GAP_M)
    outlines = unary_union([part.exterior for part in squares.parts])
    yield "kerb", outlines.difference(openings).difference(keep_out)
    for pool in polygons_of(water):
        yield "rim", unary_union([pool.exterior, *pool.interiors])
    yield from barriers_of(squares, elements, projection, keep_out)
