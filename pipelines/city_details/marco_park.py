import math

from marco_breakwater import DECK_M, PARK_SPAN_Y, across
from marco_common import Tiles, add, lerp, metres, unit

COLUMN = (146.0, -52.5)
PARK = (60.0, -265.0, 185.0, 2.0)
STATUE_KINDS = ("statue", "sculpture", "crystal_column")
SERPENT_ENDS = ((149.0, -73.0), (158.0, -50.0))
TWINS = ("Damião", "Cosme")
TOTEMS = ("totem_beads", "totem_bird", "totem_bust", "totem_horns", "totem_woman", "totem_egg")
CROWNED = ("crowned_bird_white", "crowned_bust_orange", "crowned_bird_clay", "crowned_bust_white")
PILLARS = (("pillar_short", -152.0), ("pillar_tall", -141.0))
PLATFORM_Y, PLATFORM_AT, COLUMN_SPACING_M = -116.0, -4.4, 3.4
PLATFORM_TOP_M = 1.18
BIRD_EVERY_M, BIRD_AT, BIRD_CLEARANCE_M = 5.0, -17.9, 6.0
BEASTS = (((157.0, -38.0), 250.0), ((150.5, -66.0), 300.0))


def in_park_box(spot) -> bool:
    return PARK[0] <= spot[0] <= PARK[2] and PARK[1] <= spot[1] <= PARK[3]


class Walk:
    def __init__(self, ground: list):
        self.stations = [s for s in ground if PARK_SPAN_Y[0] - 20 <= s[1][1] <= PARK_SPAN_Y[1] + 20]

    def at(self, north: float) -> tuple:
        for first, second in zip(self.stations, self.stations[1:]):
            if first[1][1] <= north <= second[1][1]:
                share = (north - first[1][1]) / (second[1][1] - first[1][1])
                return (0.0, lerp(first[1], second[1], share), first[2], first[3])
        raise SystemExit(f"o molhe não passa pela latitude do parque: {north:.0f}")

    def spot(self, north: float, offset: float) -> tuple:
        return across(self.at(north), offset)

    def bearing(self, north: float) -> float:
        return math.degrees(math.atan2(*self.at(north)[2]))


def refine_park(tiles: Tiles, ground: list) -> None:
    found = tiles.remove("objects", lambda o: o["kind"] in STATUE_KINDS and in_park_box(metres(o["point"])))
    walk = Walk(ground)
    tiles.thing("crystal_column", COLUMN, walk.bearing(COLUMN[1]), DECK_M)
    heading = math.degrees(math.atan2(*unit(*SERPENT_ENDS)))
    middle = lerp(*SERPENT_ENDS, 0.5)
    tiles.thing("serpent", middle, heading, DECK_M + 0.7)
    for spot, facing in BEASTS:
        tiles.thing("green_beast", spot, facing, DECK_M + 0.9)
    figures = sorted((metres(o["point"]) for o in found if o["kind"] == "statue"), key=lambda spot: spot[1])
    south = [spot for spot in figures if spot[1] < -70.0]
    for kind, spot in zip(TOTEMS, south):
        tiles.thing(kind, spot, walk.bearing(spot[1]) - 90, DECK_M)
    beside = [spot for spot in figures if -60.0 < spot[1] < -50.0 and math.dist(spot, COLUMN) < 8.0]
    for spot in beside[:len(TWINS)]:
        tiles.thing("twin_figure", spot, walk.bearing(spot[1]) + 180, DECK_M)
    tiles.thing("veiled_figure", walk.spot(-196.0, -11.0), walk.bearing(-196.0) + 180, DECK_M)
    tiles.thing("portal", walk.spot(-176.0, -9.6), walk.bearing(-176.0), DECK_M)
    tiles.thing("map_panel", walk.spot(-182.0, -6.0), walk.bearing(-182.0) + 90, DECK_M)
    for kind, north in PILLARS:
        tiles.thing(kind, walk.spot(north, -6.4), walk.bearing(north), DECK_M)
    tiles.thing("platform", walk.spot(PLATFORM_Y, PLATFORM_AT), walk.bearing(PLATFORM_Y), DECK_M)
    direction = walk.at(PLATFORM_Y)[2]
    for index, kind in enumerate(CROWNED):
        spot = add(walk.spot(PLATFORM_Y, PLATFORM_AT), direction, (index - 1.5) * COLUMN_SPACING_M)
        tiles.thing(kind, spot, walk.bearing(PLATFORM_Y) - 90, DECK_M + PLATFORM_TOP_M)
    north = PARK_SPAN_Y[0] + 6.0
    while north < PARK_SPAN_Y[1] - 4.0:
        spot = walk.spot(north, BIRD_AT)
        if math.dist(spot, COLUMN) > BIRD_CLEARANCE_M:
            tiles.thing("bird_plinth", spot, walk.bearing(north) - 90, DECK_M)
        north += BIRD_EVERY_M
