import math


def metres(first: tuple[float, float], second: tuple[float, float]) -> float:
    east = (first[0] - second[0]) * math.cos(math.radians(first[1]))
    return math.hypot(east, first[1] - second[1]) * 111_320
