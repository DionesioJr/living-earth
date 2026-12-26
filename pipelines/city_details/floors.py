from geometry import area_of
from pavements import SETT_STREETS
from shapely.geometry import LineString, box
from shapely.ops import unary_union

GREEN_LANDUSE = {"grass", "flowerbed", "forest", "meadow", "village_green", "recreation_ground", "cemetery"}
GREEN_NATURAL = {"water", "wood", "scrub", "grassland", "sand", "wetland"}
GREEN_LEISURE = {"park", "garden"}
COBBLES = {"sett", "cobblestone", "unhewn_cobblestone"}
MARCO_ZERO = "Praça do Marco Zero"
STREET_ORDER = {
    "footway": 0, "path": 0, "track": 1, "cycleway": 2, "pedestrian": 3, "service": 4, "living_street": 5,
    "road": 6, "unclassified": 6, "residential": 6, "busway": 7, "tertiary_link": 8, "tertiary": 9,
    "secondary_link": 10, "secondary": 11, "primary_link": 12, "primary": 13, "trunk_link": 14, "trunk": 15,
}
STREET_WIDTH_M = {
    "service": 4.0, "living_street": 6.0, "pedestrian": 6.0, "residential": 6.0, "unclassified": 7.0,
    "tertiary": 8.0, "secondary": 10.0, "primary": 12.0, "trunk": 12.0, "cycleway": 2.0,
}
WALK_WIDTH_M = {"sidewalk": 2.5, "steps": 2.0}
DEFAULT_WALK_WIDTH_M = 2.0
KERB_WALK_M = 2.5


def width_of(tags: dict, default: float) -> float:
    try:
        width = float(tags.get("width", "").replace(",", "."))
    except ValueError:
        return default
    return width if 0.5 <= width <= 30 else default


def is_at_ground(tags: dict) -> bool:
    return all(tags.get(key, "no") in ("no", "0") for key in ("bridge", "tunnel", "indoor", "layer", "covered"))


def line_area(element: dict, projection, width: float):
    path = projection.path(element.get("geometry", []))
    if len(path) < 2:
        return None
    return LineString(path).buffer(width / 2, cap_style="flat", join_style="mitre", mitre_limit=2.0)


def greens_of(elements: list, projection):
    areas = []
    for element in elements:
        tags = element.get("tags", {})
        is_green = (tags.get("landuse") in GREEN_LANDUSE or tags.get("natural") in GREEN_NATURAL
                    or tags.get("leisure") in GREEN_LEISURE and tags.get("surface") is None
                    and tags.get("place") != "square")
        if is_green and (area := area_of(element, projection)) is not None:
            areas.append(area)
    return unary_union(areas)


def squares_of(elements: list, projection):
    for element in elements:
        tags = element.get("tags", {})
        is_square = tags.get("place") == "square" or tags.get("highway") == "pedestrian" and tags.get("area") == "yes"
        is_square = is_square or "area:highway" in tags or element["type"] == "relation" and "highway" in tags
        if is_square and is_at_ground(tags) and (area := area_of(element, projection)) is not None:
            yield tags, area


def walks_of(elements: list, projection):
    for element in elements:
        tags = element.get("tags", {})
        highway = tags.get("highway")
        if element["type"] != "way" or highway not in ("footway", "steps", "pedestrian") or not is_at_ground(tags):
            continue
        if tags.get("footway") in ("crossing", "traffic_island") or tags.get("area") == "yes":
            continue
        default = STREET_WIDTH_M["pedestrian"] if highway == "pedestrian" else WALK_WIDTH_M.get(
            tags.get("footway") or highway, DEFAULT_WALK_WIDTH_M)
        if (area := line_area(element, projection, width_of(tags, default))) is not None:
            yield tags, area


def stone_streets_of(elements: list, projection):
    for element in elements:
        tags = element.get("tags", {})
        highway, surface = tags.get("highway"), tags.get("surface")
        if element["type"] != "way" or highway not in STREET_ORDER or not is_at_ground(tags) or tags.get("area") == "yes":
            continue
        if surface not in COBBLES | {"paving_stones"} or highway in ("footway", "steps"):
            continue
        if tags.get("name") in SETT_STREETS:
            continue
        width = width_of(tags, STREET_WIDTH_M.get(highway, 4.0))
        if (area := line_area(element, projection, width)) is not None:
            yield ("sett" if surface in COBBLES else "paver"), STREET_ORDER[highway], area


def street_beds_of(elements: list, projection):
    for element in elements:
        tags = element.get("tags", {})
        highway = tags.get("highway")
        if element["type"] != "way" or highway not in STREET_WIDTH_M or highway == "cycleway" or not is_at_ground(tags):
            continue
        width = width_of(tags, STREET_WIDTH_M[highway]) + 2 * KERB_WALK_M
        if (area := line_area(element, projection, width)) is not None:
            yield area


def is_marco_zero(tags: dict) -> bool:
    return MARCO_ZERO in (tags.get("name"), tags.get("name:pt"))


def build_floors(elements: list, land, water, projection, bounds) -> list:
    west, south, east, north = bounds
    frame = box(*projection.metres(west, south), *projection.metres(east, north))
    greens = greens_of(elements, projection)
    dry = frame.difference(water)
    squares = list(squares_of(elements, projection))
    marco = unary_union([area for tags, area in squares if is_marco_zero(tags)]).convex_hull
    marco = marco.difference(water)
    plazas = unary_union([area for tags, area in squares if not is_marco_zero(tags)]
                         + [area for _, area in walks_of(elements, projection)])
    plazas = plazas.difference(marco).intersection(dry)
    built = unary_union([land, *street_beds_of(elements, projection)])
    urban = built.difference(greens).difference(marco).difference(plazas).intersection(dry)
    floors = [("urban", 0, urban), ("plaza", 0, plazas), ("marco_zero", 0, marco)]
    for kind, order, area in stone_streets_of(elements, projection):
        floors.append((kind, order, area.intersection(dry)))
    return floors
