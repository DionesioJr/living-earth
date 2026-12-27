from bisect import bisect_left, bisect_right
from collections.abc import Iterator
from itertools import pairwise

from shapely import Polygon, box, make_valid, orient_polygons, set_precision
from shapely.geometry.base import BaseGeometry

Point = tuple[float, float]
Tile = tuple[int, int]
Bounds = tuple[float, float, float, float]


class Grid:
    def __init__(self, level: int, decimals: int, bounds: Bounds):
        size = 180 / 2**level
        self.decimals = decimals
        self.bounds = bounds
        self.longitudes = [round(column * size - 180, decimals) for column in range(2 ** (level + 1) + 1)]
        self.latitudes = [round(row * size - 90, decimals) for row in range(2**level + 1)]
        self.cuts = [
            sorted({*self.longitudes, bounds[0], bounds[2]}),
            sorted({*self.latitudes, bounds[1], bounds[3]}),
        ]

    def tile_of(self, point: Point) -> Tile:
        column = min(bisect_right(self.longitudes, point[0]), len(self.longitudes) - 1) - 1
        row = min(bisect_right(self.latitudes, point[1]), len(self.latitudes) - 1) - 1
        return column, len(self.latitudes) - 2 - row

    def box_of(self, tile: Tile) -> Bounds:
        column, row = tile[0], len(self.latitudes) - 2 - tile[1]
        west, south, east, north = self.bounds
        return (
            max(self.longitudes[column], west),
            max(self.latitudes[row], south),
            min(self.longitudes[column + 1], east),
            min(self.latitudes[row + 1], north),
        )

    def contains(self, point: Point) -> bool:
        west, south, east, north = self.bounds
        return west <= point[0] <= east and south <= point[1] <= north

    def snap(self, point: Point) -> Point:
        return round(point[0], self.decimals), round(point[1], self.decimals)

    def crossings(self, start: Point, end: Point) -> list[Point]:
        found = []
        for axis, cuts in enumerate(self.cuts):
            low, high = sorted((start[axis], end[axis]))
            other = 1 - axis
            for cut in cuts[bisect_right(cuts, low) : bisect_left(cuts, high)]:
                fraction = (cut - start[axis]) / (end[axis] - start[axis])
                value = round(start[other] + (end[other] - start[other]) * fraction, self.decimals)
                found.append((fraction, (value, cut) if axis else (cut, value)))
        return [point for _, point in sorted(found)]

    def split(self, points: list[Point]) -> list[Point]:
        snapped = [self.snap(point) for point in points]
        result = snapped[:1]
        for start, end in pairwise(snapped):
            for point in (*self.crossings(start, end), end):
                if point != result[-1]:
                    result.append(point)
        return result


def clip_line(points: list[Point], grid: Grid) -> list[tuple[Tile, list[Point]]]:
    pieces = []
    current = None
    for start, end in pairwise(grid.split(points)):
        middle = (start[0] + end[0]) / 2, (start[1] + end[1]) / 2
        tile = grid.tile_of(middle) if grid.contains(middle) else None
        if tile is not None and tile == current:
            pieces[-1][1].append(end)
        elif tile is not None:
            pieces.append((tile, [start, end]))
        current = tile
    return pieces


def polygons_of(geometry: BaseGeometry) -> list[Polygon]:
    parts = getattr(geometry, "geoms", [geometry])
    return [part for part in parts if part.geom_type == "Polygon" and not part.is_empty]


def repair(geometry: BaseGeometry, decimals: int) -> BaseGeometry:
    if not geometry.is_valid:
        geometry = make_valid(geometry, method="structure", keep_collapsed=False)
    return set_precision(geometry, 10**-decimals)


def rings_of(polygon: Polygon) -> list[list[Point]]:
    oriented = orient_polygons(polygon)
    return [list(ring.coords) for ring in (oriented.exterior, *oriented.interiors)]


def clip_area(geometry: BaseGeometry, grid: Grid) -> Iterator[tuple[Tile, list[list[Point]]]]:
    for polygon in polygons_of(repair(geometry, grid.decimals)):
        shell, *holes = [grid.split(ring) for ring in rings_of(polygon)]
        divided = Polygon(shell, holes)
        if not divided.is_valid:
            divided = make_valid(divided, method="structure", keep_collapsed=False)
        west, south, east, north = divided.bounds
        left, top = grid.tile_of((max(west, grid.bounds[0]), min(north, grid.bounds[3])))
        right, bottom = grid.tile_of((min(east, grid.bounds[2]), max(south, grid.bounds[1])))
        for x in range(left, right + 1):
            for y in range(top, bottom + 1):
                for part in polygons_of(divided.intersection(box(*grid.box_of((x, y))))):
                    yield (x, y), [[grid.snap(point) for point in ring] for ring in rings_of(part)]
