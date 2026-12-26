import json
import math

from geometry import area_of, lines_of
from shapely import STRtree
from shapely.geometry import LineString, Point, box
from shapely.ops import unary_union
from shapely.validation import make_valid
from street_index import DRAW_ORDER, point_at

SETT_STREETS = {"Rua do Bom Jesus"}
DRAWN_WALK_STREETS = {"Avenida Rio Branco"}
SCROLLED_WALK_STREETS = {"Avenida Marquês de Olinda"}
SHORTEST_KERB_M = 0.6
PLAIN_WALK_STREETS = {"Rua do Bom Jesus"}
WALK_BAND_M = 4.5
STREET_SURFACES = {"paver", "sett", "rail", "paint"}
TUCKED_UNDER_EDGE_M = 0.25
NARROWEST_CUT_M = 0.5
TRAM_AREA = (-34.874, -8.067, -34.868, -8.058)
RAIL_GAUGE_M = 1.0
RAIL_WIDTH_M = 0.07
SYNAGOGUE_WAY = 371960112
PLANTERS = 4
PLANTER_SPACING_M = 2.8
PLANTER_FROM_KERB_M = 0.7


def surfaced(streets: list) -> list:
    return [street for street in streets if not street.bridge]


class Carriageways:
    def __init__(self, streets: list):
        self.areas = [street.line.buffer(max(street.half - TUCKED_UNDER_EDGE_M, NARROWEST_CUT_M), quad_segs=3)
                      for street in surfaced(streets) if street.drivable]
        self.tree = STRtree(self.areas)

    def cut(self, kind: str, area):
        if kind in STREET_SURFACES or area.is_empty:
            return area
        found = self.tree.query(area, predicate="intersects")
        if not len(found):
            return area
        frame = box(*area.bounds)
        return make_valid(area).difference(unary_union([self.areas[i].intersection(frame) for i in found]))


def ribbons_of(streets: list, names: set, margin: float = 0.0):
    return unary_union([street.line.buffer(street.half + margin, cap_style="flat", join_style="mitre", mitre_limit=2.0)
                        for street in streets if street.name in names])


def stone_floors(streets: list, dry) -> list:
    return [("sett", DRAW_ORDER.get(street.kind, 6), ribbons_of([street], SETT_STREETS).intersection(dry))
            for street in surfaced(streets) if street.name in SETT_STREETS]


def walk_floors(streets: list, dry) -> list:
    found = []
    reach = WALK_BAND_M
    for kind, names in (("portuguese", DRAWN_WALK_STREETS), ("portuguese_plain", PLAIN_WALK_STREETS),
                        ("portuguese_scrolls", SCROLLED_WALK_STREETS)):
        chosen = [street for street in surfaced(streets) if street.name in names]
        band = ribbons_of(chosen, names, reach)
        near = [street for street in surfaced(streets) if street.line.distance(band) < street.half]
        ribbons = unary_union([street.line.buffer(street.half, quad_segs=3) for street in near])
        found.append((kind, 0, band.difference(ribbons).intersection(dry)))
    return found


def painted_kerbs(streets: list, dry) -> list:
    chosen = [street for street in surfaced(streets) if street.name in SCROLLED_WALK_STREETS]
    around = ribbons_of(chosen, SCROLLED_WALK_STREETS, WALK_BAND_M)
    others = unary_union([street.line.buffer(street.half + 0.05) for street in surfaced(streets)
                          if street.name not in SCROLLED_WALK_STREETS and street.line.distance(around) < street.half])
    found = []
    for street in chosen:
        for side in (-1, 1):
            edge = street.line.offset_curve(side * street.half, join_style="mitre")
            for part in lines_of(edge.intersection(dry).difference(others).simplify(0.1)):
                if part.length >= SHORTEST_KERB_M:
                    found.append(part)
    return found


def rail_floors(centre: dict, streets: list, paved, projection) -> list:
    west, south, east, north = TRAM_AREA
    frame = box(*projection.metres(west, south), *projection.metres(east, north))
    near = [street for street in surfaced(streets) if street.line.intersects(frame)]
    ribbons = [(DRAW_ORDER.get(street.kind, 6), street.line.buffer(street.half)) for street in near]
    open_ground = paved.difference(unary_union([area for _, area in ribbons]))
    grounds = [(0, open_ground), *ribbons]
    floors = []
    for element in centre["elements"]:
        if element.get("tags", {}).get("railway") != "disused":
            continue
        axis = LineString(projection.path(element["geometry"])).intersection(frame)
        for part in lines_of(axis):
            rails = unary_union([part.offset_curve(side * RAIL_GAUGE_M / 2).buffer(RAIL_WIDTH_M / 2, cap_style="flat")
                                 for side in (-1, 1)])
            for order, ground in grounds:
                floors.append(("rail", order, rails.intersection(ground)))
    return floors


def planters(centre: dict, streets: list, projection) -> list:
    synagogue = next((area_of(element, projection) for element in centre["elements"]
                      if element["type"] == "way" and element["id"] == SYNAGOGUE_WAY), None)
    chosen = [street for street in streets if street.name in SETT_STREETS]
    if synagogue is None or not chosen:
        return []
    door = synagogue.centroid
    street = min(chosen, key=lambda street: street.line.distance(door))
    middle = street.line.project(door)
    found = []
    for index in range(PLANTERS):
        along = middle + (index - (PLANTERS - 1) / 2) * PLANTER_SPACING_M
        x, y = point_at(street.line, along)
        away = Point(x, y).distance(door)
        reach = (street.half + PLANTER_FROM_KERB_M) / away
        spot = (x + (door.x - x) * reach, y + (door.y - y) * reach)
        found.append({"kind": "palm_planter", "point": spot,
                      "heading": round(math.degrees(math.atan2(x - door.x, y - door.y)) % 360, 1)})
    return found


def blocks(centre: dict, projection) -> list:
    return [{"kind": "stone_block", "point": projection.metres(element["lon"], element["lat"]), "heading": 0.0}
            for element in centre["elements"]
            if element["type"] == "node" and element.get("tags", {}).get("barrier") == "block"]


def read_centre(source) -> dict:
    return json.loads((source / "osm_centre.json").read_text(encoding="utf-8"))
