import math

import numpy
from shapely import LineString, Polygon, box
from shapely.affinity import affine_transform
from shapely.ops import unary_union

THRESHOLD_START_M = 6.0
THRESHOLD_LENGTH_M = 30.0
STRIPE_WIDTH_M = 1.8
STRIPES_BY_WIDTH = ((60, 16), (45, 12), (30, 8), (23, 6), (18, 4))
NUMBER_START_M = 48.0
NUMBER_HEIGHT_M = 9.0
NUMBER_WIDTH_M = 3.0
NUMBER_SPACING_M = 2.3
NUMBER_STROKE_M = 0.8
CENTER_START_M = 69.0
CENTER_DASH_M = 30.0
CENTER_GAP_M = 20.0
CENTER_WIDTH_M = 0.9
SIDE_WIDTH_M = 0.9
TAXI_LINE_WIDTH_M = 0.3
SEGMENTS = {
    "0": "abcdef", "1": "bc", "2": "abged", "3": "abgcd", "4": "fgbc",
    "5": "afgcd", "6": "afgedc", "7": "abc", "8": "abcdefg", "9": "abcdfg",
}


def digit(value: str) -> Polygon:
    width, height, stroke = NUMBER_WIDTH_M, NUMBER_HEIGHT_M, NUMBER_STROKE_M
    if value == "1":
        return box((width - stroke) / 2, 0, (width + stroke) / 2, height)
    middle = height / 2
    bars = {
        "a": box(0, height - stroke, width, height),
        "b": box(width - stroke, middle, width, height),
        "c": box(width - stroke, 0, width, middle),
        "d": box(0, 0, width, stroke),
        "e": box(0, 0, stroke, middle),
        "f": box(0, middle, stroke, height),
        "g": box(0, middle - stroke / 2, width, middle + stroke / 2),
    }
    return unary_union([bars[name] for name in SEGMENTS[value]])


def heading(start: numpy.ndarray, end: numpy.ndarray) -> float:
    east, north = end - start
    return math.degrees(math.atan2(east, north)) % 360


def angle_between(first: float, second: float) -> float:
    return abs((first - second + 180) % 360 - 180)


def paint_runway(start: numpy.ndarray, end: numpy.ndarray, width: float, idents: list[str]) -> list[Polygon]:
    length = float(numpy.hypot(*(end - start)))
    along = (end - start) / length
    painted = []

    def place(shape: Polygon, origin: numpy.ndarray, forward: numpy.ndarray) -> None:
        right = numpy.array([forward[1], -forward[0]])
        painted.append(affine_transform(shape, [right[0], forward[0], right[1], forward[1], origin[0], origin[1]]))

    stripes = next((count for minimum, count in STRIPES_BY_WIDTH if width >= minimum - 1), 0)
    for origin, forward in ((start, along), (end, -along)):
        for index in range(stripes // 2):
            inner = STRIPE_WIDTH_M * (1 + 2 * index)
            for side in (1, -1):
                left, right = sorted((side * inner, side * (inner + STRIPE_WIDTH_M)))
                stripe = box(left, THRESHOLD_START_M, right, THRESHOLD_START_M + THRESHOLD_LENGTH_M)
                place(stripe, origin, forward)
        if len(idents) == 2:
            course = heading(origin, origin + forward)
            text = min(idents, key=lambda ident: angle_between(course, int(ident[:2]) * 10))[:2]
            total = len(text) * NUMBER_WIDTH_M + (len(text) - 1) * NUMBER_SPACING_M
            for index, value in enumerate(text):
                offset = -total / 2 + index * (NUMBER_WIDTH_M + NUMBER_SPACING_M)
                place(affine_transform(digit(value), [1, 0, 0, 1, offset, NUMBER_START_M]), origin, forward)
    position = CENTER_START_M
    while position + CENTER_DASH_M <= length - CENTER_START_M:
        place(box(-CENTER_WIDTH_M / 2, position, CENTER_WIDTH_M / 2, position + CENTER_DASH_M), start, along)
        position += CENTER_DASH_M + CENTER_GAP_M
    edge = width / 2 - SIDE_WIDTH_M
    for left in (-width / 2, edge):
        place(box(left, 0, left + SIDE_WIDTH_M, length), start, along)
    return painted


def paint_taxiway(line: LineString) -> Polygon:
    return line.buffer(TAXI_LINE_WIDTH_M / 2, cap_style="flat")
