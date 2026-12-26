import numpy
from shapely import Point
from shapely.strtree import STRtree


class TrackIndex:
    def __init__(self, tracks: list, plane):
        self.plane = plane
        self.points, self.lift, self.span, self.share, self.owner = [], [], [], [], []
        for track in tracks:
            if track.tunnel:
                continue
            for index, point in enumerate(track.points):
                self.points.append(point)
                self.lift.append(float(track.lift[index]))
                self.span.append(track.span)
                self.share.append(share_along(track.span, point))
                self.owner.append(track)
        self.tree = STRtree([Point(p) for p in self.points])

    def nearest(self, point) -> int:
        return int(self.tree.nearest(Point(point)))

    def place(self, point, lift: float | None = None, span="near") -> list:
        near = self.nearest(point)
        if span == "near":
            span = self.span[near]
        return [*self.plane.degrees(point), round(self.lift[near] if lift is None else lift, 2),
                None if span is None else tuple(map(tuple, span)), round(share_along(span, point), 4)]


def share_along(span, point) -> float:
    if span is None:
        return 0.0
    start, end = numpy.array(span[0]), numpy.array(span[1])
    along = end - start
    share = float(numpy.dot(numpy.asarray(point) - start, along) / max(float(numpy.dot(along, along)), 1e-9))
    return min(max(share, 0.0), 1.0)
