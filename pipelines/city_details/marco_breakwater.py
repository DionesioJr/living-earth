import math
import random

from marco_common import Tiles, add, lerp, metres, unit

LINE_WAYS = (759422396, 759422395)
STEP_M = 8.0
ROAD = (-10.25, -5.5)
SEA_WALL_AT = -5.25
DECK_M = 0.85
HARBOUR_WIDEST_M, HARBOUR_DEFAULT_M = 31.0, 24.0
SEA_ROWS = ((-3.6, 2.3, 0.35), (-0.4, 2.3, 0.1), (3.2, 2.5, -0.35), (6.8, 2.6, -0.8), (10.6, 2.9, -1.3),
            (14.4, 3.0, -1.6), (18.2, 3.6, -1.9))
LARGE = ("rock_large", "rock_round", "rock_flat")
SMALL = ("rock_small", "rock_shard")
LAMP_EVERY_M = 28.0
PARK_SPAN_Y = (-262.0, -2.0)
PARK_FENCE = -19.0
GUTTER = (-7.5, -5.5)
MOSAIC_FROM_Y = -160.0


def centre_line(ways: dict) -> list:
    line = []
    for way in LINE_WAYS:
        line += [spot for spot in ways[way] if not line or math.dist(spot, line[-1]) > 1.0]
    return line


def stations(line: list, spacing: float):
    travelled = 0.0
    passed = 0.0
    for a, b in zip(line, line[1:]):
        length = math.dist(a, b)
        direction = unit(a, b)
        while travelled < length:
            yield passed + travelled, lerp(a, b, travelled / length), direction
            travelled += spacing
        travelled -= length
        passed += length


def east_of(direction) -> tuple:
    return direction[1], -direction[0]


def harbour_reach(spot, direction, coast: list) -> float:
    east = east_of(direction)
    nearest = None
    for way in coast:
        for a, b in zip(way, way[1:]):
            edge = (b[0] - a[0], b[1] - a[1])
            ray = (-east[0], -east[1])
            cross = ray[0] * edge[1] - ray[1] * edge[0]
            if abs(cross) < 1e-9:
                continue
            gap = (a[0] - spot[0], a[1] - spot[1])
            reach = (gap[0] * edge[1] - gap[1] * edge[0]) / cross
            share = (gap[0] * ray[1] - gap[1] * ray[0]) / cross
            if 0.0 <= share <= 1.0 and 0.0 < reach < 90.0 and (nearest is None or reach < nearest):
                nearest = reach
    return HARBOUR_DEFAULT_M if nearest is None else min(max(nearest, 13.0), HARBOUR_WIDEST_M)


def survey(line: list, coast: list) -> list:
    found = list(stations(line, STEP_M))
    reaches = [harbour_reach(spot, direction, coast) for _, spot, direction in found]
    smooth = [sum(reaches[max(i - 3, 0):i + 4]) / len(reaches[max(i - 3, 0):i + 4]) for i in range(len(reaches))]
    return [(travelled, spot, direction, reach) for (travelled, spot, direction), reach in zip(found, smooth)]


def across(station, offset: float) -> tuple:
    return add(station[1], east_of(station[2]), offset)


def in_park(spot) -> bool:
    return PARK_SPAN_Y[0] <= spot[1] <= PARK_SPAN_Y[1]


def strip(tiles: Tiles, kind: str, first, second, near: float, far: float) -> None:
    tiles.floor(kind, [across(first, near), across(second, near), across(second, far), across(first, far)])


def deck(tiles: Tiles, ground: list) -> None:
    for first, second in zip(ground, ground[1:]):
        for near, far in ((-first[3] - 9.0, -12.0), (-12.0, 2.0), (2.0, 20.0)):
            strip(tiles, "shoal", first, second, near, far)
        if in_park(first[1]):
            floor = "sett_fan" if first[1][1] < MOSAIC_FROM_Y else "mosaic_arc"
            tiles.floor("rubble", [across(first, -first[3]), across(second, -second[3]),
                                   across(second, PARK_FENCE), across(first, PARK_FENCE)])
            strip(tiles, floor, first, second, PARK_FENCE, GUTTER[0])
            strip(tiles, "wet_concrete", first, second, *GUTTER)
            tiles.edge("rope_fence", across(first, PARK_FENCE), across(second, PARK_FENCE))
        else:
            tiles.floor("rubble", [across(first, -first[3]), across(second, -second[3]),
                                   across(second, ROAD[0]), across(first, ROAD[0])])
            strip(tiles, "causeway", first, second, *ROAD)
            tiles.edge("water_limit", across(first, -first[3] + 0.6), across(second, -second[3] + 0.6))
        strip(tiles, "rubble", first, second, ROAD[1], -3.4)
        tiles.edge("sea_wall", across(first, SEA_WALL_AT), across(second, SEA_WALL_AT))
        if in_park(first[1]) != in_park(second[1]):
            tiles.edge("water_limit", across(second, -second[3] + 0.6), across(second, PARK_FENCE))
    for station in (ground[0], ground[-1]):
        tiles.edge("water_limit", across(station, -station[3]), across(station, SEA_WALL_AT))


def rocks(tiles: Tiles, line: list, ground: list, dice: random.Random) -> None:
    for offset, spacing, height in SEA_ROWS:
        for _, spot, direction in stations(line, spacing):
            moved = add(add(spot, east_of(direction), offset + dice.uniform(-1.1, 1.1)), direction,
                        dice.uniform(-0.8, 0.8))
            tiles.thing(dice.choice(LARGE), moved, dice.uniform(0, 360), height + dice.uniform(-0.3, 0.45),
                        length_m=round(dice.uniform(0.75, 1.35), 2))
    reach_at = lambda travelled: ground[min(int(travelled / STEP_M), len(ground) - 1)][3]
    for offset, spacing, height in ((-2.4, 1.6, -1.1), (-0.9, 1.3, -0.55), (0.5, 1.1, -0.05), (1.9, 1.4, 0.35),
                                    (3.6, 1.8, 0.5)):
        for travelled, spot, direction in stations(line, spacing):
            moved = add(spot, east_of(direction), -reach_at(travelled) + offset + dice.uniform(-0.5, 0.5))
            tiles.thing(dice.choice(SMALL), moved, dice.uniform(0, 360), height + dice.uniform(-0.2, 0.25),
                        length_m=round(dice.uniform(0.7, 1.5), 2))


def road_fittings(tiles: Tiles, line: list) -> None:
    park_door = None
    for _, spot, direction in stations(line, LAMP_EVERY_M):
        heading = math.degrees(math.atan2(*east_of(direction)))
        if in_park(spot) and spot[1] > MOSAIC_FROM_Y - 60.0:
            continue
        tiles.thing("lamp", add(spot, east_of(direction), ROAD[0] - 0.7), heading, DECK_M)
    for _, spot, direction in stations(line, 2.0):
        if park_door is None and spot[1] >= PARK_SPAN_Y[0] - 6.0:
            park_door = (spot, direction)
    for spot, direction in (next(iter((s, d) for _, s, d in stations(line, STEP_M))), park_door):
        for i in range(4):
            moved = add(spot, east_of(direction), ROAD[0] + 0.55 + i * 1.22)
            tiles.thing("concrete_bollard", moved, raise_m=DECK_M)


def refine_breakwater(tiles: Tiles, ways: dict) -> list:
    line = centre_line(ways)
    ground = survey(line, ways["coast"])
    deck(tiles, ground)
    rocks(tiles, line, ground, random.Random(1922))
    road_fittings(tiles, line)
    return ground


def bounds_of(ground: list) -> list:
    spots = [across(station, offset) for station in ground for offset in (-station[3] - 6, 22.0)]
    return [min(s[0] for s in spots), min(s[1] for s in spots), max(s[0] for s in spots), max(s[1] for s in spots)]
