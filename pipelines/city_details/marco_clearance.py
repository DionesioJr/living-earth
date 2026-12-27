import math

from marco_common import Tiles, metres

WALKED = ("sett_fan", "mosaic_arc", "wet_concrete", "causeway")
ROCK_REACH_M = 0.9
CELL_M = 20.0


def inside(spot, ring: list) -> bool:
    x, y = spot
    crossed = False
    for (x1, y1), (x2, y2) in zip(ring, ring[1:] + ring[:1]):
        if (y1 > y) != (y2 > y) and x < (x2 - x1) * (y - y1) / (y2 - y1) + x1:
            crossed = not crossed
    return crossed


def cells_of(ring: list) -> list:
    low = [math.floor((min(spot[axis] for spot in ring) - ROCK_REACH_M) / CELL_M) for axis in (0, 1)]
    high = [math.floor((max(spot[axis] for spot in ring) + ROCK_REACH_M) / CELL_M) for axis in (0, 1)]
    return [(x, y) for x in range(low[0], high[0] + 1) for y in range(low[1], high[1] + 1)]


def clear_walkway(tiles: Tiles) -> int:
    near = {}
    for floor in tiles.every("floors"):
        if floor["kind"] in WALKED:
            ring = [metres(point) for point in floor["rings"][0]]
            for cell in cells_of(ring):
                near.setdefault(cell, []).append(ring)

    def is_on_the_way(item: dict) -> bool:
        if not item["kind"].startswith("rock_"):
            return False
        x, y = metres(item["point"])
        rings = near.get((math.floor(x / CELL_M), math.floor(y / CELL_M)), [])
        around = [(x, y)] + [(x + ROCK_REACH_M * math.cos(turn), y + ROCK_REACH_M * math.sin(turn))
                             for turn in (math.tau * step / 8 for step in range(8))]
        return any(inside(spot, ring) for ring in rings for spot in around)

    return len(tiles.remove("objects", is_on_the_way))
