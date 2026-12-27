import math

from marco_common import Tiles, add, lerp, metres, unit
from pavements import Carriageways
from shapely.geometry import LineString, Point, Polygon, box
from shapely import make_valid
from shapely.ops import linemerge, unary_union

ROSE_CENTRE = (-69.0, 39.0)
SOUTH_ENDS = ((-62.0, -16.0), (-100.0, 5.0))
BORDER_M, AZULEJO_M = 2.4, 0.75
KERB_REACH_M, SHORTEST_PIECE_M = 0.5, 0.6
STREET_SIDE = Polygon([(-130.0, -2.0), (-55.0, -2.0), (-55.0, 110.0), (-130.0, 110.0)])
SOUTH_BANDS = (("diagonal_grey", 0.0, 3.0), ("grooved", 3.0, 4.4), ("rosy_sett", 4.4, 14.0))
SOUTH_BULGE_M = 2.5
ROAD_ORDER = 13
QUAY_WALLS = (692334721, 692334722, 692334723)
QUAY_SPAN_Y = (-125.0, 85.0)
STAIRS_CLEARANCE_M = 3.2
PIECE_M = 4.0
AREA = (-112.0, -35.0, -18.0, 98.0)
AVENUE_BESIDE = (-55.0, 122.0)
AVENUE_SPAN = box(-80.0, 92.0, 20.0, 260.0)
ZEBRA_FROM_M, ZEBRA_STRIPES = 5.0, 14
AVENUE_REACH_M, DRAIN_INLAND_M = 18.0, 1.25
NEARBY_STREETS_M = 400.0
STUB_OFFSET_M, STUB_SPACING_M = 4.65, 1.45
STUB_WEST_END_X = -89.0
SAME_SEAT_M = 1.0
BIG_BINS = ((-75.4, -9.8), (-78.9, -8.3))
UTILITY_POLES = ((-86.0, 8.0),)


def inside(spot, area=AREA) -> bool:
    return area[0] <= spot[0] <= area[2] and area[1] <= spot[1] <= area[3]


def outline(tiles: Tiles) -> list:
    rings = [floor["rings"][0] for floor in tiles.every("floors") if floor["kind"] == "marco_zero"]
    return [metres(point) for point in max(rings, key=len)]


def street_side(ring: list, streets: list) -> list:
    square = Polygon(ring)
    near = [area for area in Carriageways(streets).areas if area.intersects(square)]
    roads = unary_union(near)
    visible = square.difference(roads)
    visible = max(getattr(visible, "geoms", [visible]), key=lambda part: part.area)
    edge = visible.exterior.intersection(roads.buffer(KERB_REACH_M)).intersection(STREET_SIDE)
    lines = [part for part in getattr(edge, "geoms", [edge]) if isinstance(part, LineString)]
    merged = linemerge(lines) if len(lines) > 1 else lines[0]
    longest = max(getattr(merged, "geoms", [merged]), key=lambda part: part.length).simplify(0.2)
    chain = [longest.coords[0]]
    for spot in longest.coords[1:]:
        if math.dist(spot, chain[-1]) > SHORTEST_PIECE_M:
            chain.append(spot)
    return chain if chain[0][1] < chain[-1][1] else chain[::-1]


def toward(spot, direction, target) -> tuple:
    normal = (-direction[1], direction[0])
    sign = 1.0 if (target[0] - spot[0]) * normal[0] + (target[1] - spot[1]) * normal[1] > 0 else -1.0
    return normal[0] * sign, normal[1] * sign


def offset(chain: list, distance: float) -> list:
    normals = [toward(a, unit(a, b), ROSE_CENTRE) for a, b in zip(chain, chain[1:])]
    moved = []
    for index, spot in enumerate(chain):
        near = normals[max(index - 1, 0)], normals[min(index, len(normals) - 1)]
        mean = unit((0, 0), add(near[0], near[1]))
        stretch = distance / max(mean[0] * near[0][0] + mean[1] * near[0][1], 0.5)
        moved.append(add(spot, mean, stretch))
    return moved


def bands(tiles: Tiles, kind: str, outer: list, inner: list, order: int = 0) -> None:
    for index in range(len(outer) - 1):
        tiles.floor(kind, [outer[index], outer[index + 1], inner[index + 1], inner[index]], order)


def along(chain: list, spacing: float, start: float = 0.0):
    travelled = start
    for a, b in zip(chain, chain[1:]):
        length = math.dist(a, b)
        while travelled < length:
            yield lerp(a, b, travelled / length), unit(a, b)
            travelled += spacing
        travelled -= length


def heading_of(direction) -> float:
    return math.degrees(math.atan2(direction[0], direction[1]))


def south_arc() -> tuple[list, list]:
    start, end = SOUTH_ENDS
    direction = unit(start, end)
    out = toward(lerp(start, end, 0.5), direction, ROSE_CENTRE)
    out = (-out[0], -out[1])
    arc = [add(lerp(start, end, i / 12), out, SOUTH_BULGE_M * 4 * (i / 12) * (1 - i / 12)) for i in range(13)]
    return arc, [out] * len(arc)


def pave_south(tiles: Tiles) -> None:
    arc, outs = south_arc()
    for kind, near, far in SOUTH_BANDS:
        first = [add(spot, out, near) for spot, out in zip(arc, outs)]
        second = [add(spot, out, far) for spot, out in zip(arc, outs)]
        bands(tiles, kind, first, second)


def crossing(tiles: Tiles, chain: list, streets: list) -> None:
    part = [spot for spot in chain if spot[1] > 45.0]
    roads = unary_union(Carriageways(streets).areas)
    reach = Polygon(offset(part, -0.15) + offset(part, -AVENUE_REACH_M)[::-1])
    paved = make_valid(reach).intersection(make_valid(roads.buffer(KERB_REACH_M)))
    for piece in getattr(paved, "geoms", [paved]):
        if isinstance(piece, Polygon) and piece.area > 1.0:
            tiles.floor("herringbone", list(piece.exterior.coords)[:-1], ROAD_ORDER)
    spot, direction = next(along(part, 100.0, ZEBRA_FROM_M))
    out = toward(spot, direction, ROSE_CENTRE)
    out = (-out[0], -out[1])
    for stripe in range(ZEBRA_STRIPES):
        near_side = add(spot, out, 0.4 + 0.95 * stripe)
        far_side = add(spot, out, 0.9 + 0.95 * stripe)
        if not roads.contains(Point(far_side)):
            break
        ring = [add(near_side, direction, -2.4), add(far_side, direction, -2.4),
                add(far_side, direction, 2.4), add(near_side, direction, 2.4)]
        tiles.floor("paint", ring, ROAD_ORDER + 1)


def drain(tiles: Tiles, lines: list) -> None:
    for first, second in lines:
        direction = unit(first, second)
        middle = lerp(first, second, 0.5)
        inward = toward(middle, direction, ROSE_CENTRE)
        for share in (0.25, 0.75):
            spot = add(lerp(first, second, share), inward, DRAIN_INLAND_M)
            tiles.thing("drain_grate", spot, heading_of(direction) + 90)


def line_stubs(tiles: Tiles) -> None:
    arc, outs = south_arc()
    edge = [add(spot, out, STUB_OFFSET_M) for spot, out in zip(arc, outs)]
    for spot, direction in along(edge, STUB_SPACING_M, 0.6):
        if spot[0] < STUB_WEST_END_X:
            continue
        tiles.thing("quay_stub", spot, heading_of(direction))


def quay_wall(tiles: Tiles, ways: dict) -> None:
    stairs = [metres(o["point"]) for o in tiles.every("objects") if o["kind"] == "water_stairs"]
    lines = []
    for way in QUAY_WALLS:
        for a, b in zip(ways[way], ways[way][1:]):
            pieces = max(1, round(math.dist(a, b) / PIECE_M))
            for i in range(pieces):
                first, second = lerp(a, b, i / pieces), lerp(a, b, (i + 1) / pieces)
                middle = lerp(first, second, 0.5)
                if not QUAY_SPAN_Y[0] <= middle[1] <= QUAY_SPAN_Y[1]:
                    continue
                if all(math.dist(middle, gap) > STAIRS_CLEARANCE_M for gap in stairs):
                    lines.append((first, second))
    for first, second in lines:
        tiles.edge("quay_rail", first, second)
    drain(tiles, lines)

    def doubled(edge: dict) -> bool:
        if edge["kind"] != "wall":
            return False
        middle = lerp(*(metres(p) for p in edge["line"]), 0.5)
        return any(math.dist(middle, lerp(a, b, 0.5)) < 3.0 for a, b in lines)

    tiles.remove("edges", doubled)


def furnish(tiles: Tiles, chain: list, palms: list) -> None:
    near = [spot for spot in palms if inside(spot)]
    for spot in near:
        tiles.thing("palm_pit", spot, raise_m=0.012)
    seats = tiles.remove("objects", lambda o: o["kind"] == "bench" and inside(metres(o["point"])))
    for seat in seats:
        tiles.thing("granite_bench", metres(seat["point"]), seat.get("heading", 0.0))
    southern = sorted((spot for spot in near if spot[1] < 0.0), key=lambda spot: spot[0])
    taken = [metres(seat["point"]) for seat in seats]
    for a, b in zip(southern, southern[1:]):
        middle = lerp(a, b, 0.5)
        if 4.5 < math.dist(a, b) < 20.0 and all(math.dist(middle, seat) > SAME_SEAT_M for seat in taken):
            tiles.thing("granite_bench", middle, heading_of(unit(a, b)) + 90)
    for spot, direction in along(offset(chain, AZULEJO_M + BORDER_M + 0.9), 15.0, 6.0):
        tiles.thing("drum", spot, heading_of(direction))
    singer = tiles.remove("objects", lambda o: o["kind"] == "statue" and math.dist(metres(o["point"]), (-67, -9)) < 3)
    for statue in singer:
        tiles.thing("drum_figure", metres(statue["point"]), 280.0)
    tiles.thing("map_plaque", (-77.0, -9.0), 30.0)
    for spot in BIG_BINS:
        tiles.thing("big_bin", spot)
    for spot in UTILITY_POLES:
        tiles.thing("utility_pole", spot, 30.0)
    for spot in ((-83.0, -5.0), (-60.5, -12.5), (-47.0, 77.0)):
        tiles.thing("pole_bins", spot, 30.0)


def yellow_kerb(tiles: Tiles, streets: list) -> None:
    drivable = [street for street in streets if street.drivable and not street.bridge]
    avenue = min(drivable, key=lambda street: street.line.distance(Point(AVENUE_BESIDE)))
    sides = [avenue.line.offset_curve(sign * (avenue.half + 0.1)) for sign in (1.0, -1.0)]
    east = max(sides, key=lambda side: side.centroid.x).intersection(AVENUE_SPAN)
    for part in getattr(east, "geoms", [east]):
        for first, second in zip(part.coords, part.coords[1:]):
            tiles.edge("painted_kerb", first, second)


def refine_square(tiles: Tiles, ways: dict, palms: list, streets: list) -> None:
    streets = [street for street in streets if street.line.distance(Point(ROSE_CENTRE)) < NEARBY_STREETS_M]
    chain = street_side(outline(tiles), streets)
    inner = offset(chain, AZULEJO_M)
    bands(tiles, "azulejo", chain, inner)
    bands(tiles, "square_border", inner, offset(chain, AZULEJO_M + BORDER_M))
    pave_south(tiles)
    crossing(tiles, chain, streets)
    line_stubs(tiles)
    quay_wall(tiles, ways)
    furnish(tiles, chain, palms)
    yellow_kerb(tiles, streets)
