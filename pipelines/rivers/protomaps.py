import gzip
import math

import mapbox_vector_tile
import numpy
from shapely import Point, box, clip_by_rect, make_valid, transform
from shapely.affinity import affine_transform
from shapely.geometry import shape
from shapely.geometry.base import BaseGeometry

EXTENT = 4096
LINE_CLASSES = ("river", "canal")
IGNORED_AREAS = {"ocean", "swimming_pool", "reef", "fountain"}
LAYER_FIELD = 3


def read_varint(content: bytes, position: int) -> tuple[int, int]:
    value = shift = 0
    while True:
        byte = content[position]
        position += 1
        value |= (byte & 0x7F) << shift
        shift += 7
        if byte < 0x80:
            return value, position


def water_layer(content: bytes) -> bytes | None:
    position = 0
    while position < len(content):
        start = position
        key, position = read_varint(content, position)
        length, position = read_varint(content, position)
        end = position + length
        if key >> 3 == LAYER_FIELD and b"\x0a\x05water" in content[position : min(end, position + 16)]:
            return content[start:end]
        position = end
    return None


def is_latin(text: str) -> bool:
    return all(ord(character) < 0x250 or 0x1E00 <= ord(character) < 0x2100 for character in text)


def name_of(properties: dict) -> str | None:
    local = properties.get("name")
    portuguese, english = properties.get("name:pt"), properties.get("name:en")
    if portuguese:
        return portuguese
    if local and is_latin(local):
        return local
    return english or local


def to_degrees(geometry: BaseGeometry, zoom: int, x: int, y: int) -> BaseGeometry:
    world = EXTENT * 2**zoom

    def convert(points):
        longitude = (x * EXTENT + points[:, 0]) / world * 360 - 180
        latitude = numpy.degrees(numpy.arctan(numpy.sinh(math.pi * (1 - 2 * (y * EXTENT + points[:, 1]) / world))))
        return numpy.column_stack((longitude, latitude))

    return transform(geometry, convert)


def read_features(content: bytes, zoom: int, x: int, y: int) -> tuple[list, list]:
    layer = water_layer(gzip.decompress(content))
    if layer is None:
        return [], []
    decoded = mapbox_vector_tile.decode(layer, default_options={"y_coord_down": True})["water"]["features"]
    lines, areas, names = [], [], []
    for index, feature in enumerate(decoded):
        properties, kind = feature["properties"], feature["properties"].get("kind")
        geometry = shape(feature["geometry"])
        identifier = (x << 34) | (y << 24) | index
        if geometry.geom_type == "Point":
            name = name_of(properties)
            if name and kind not in IGNORED_AREAS and 0 <= geometry.x < EXTENT and 0 <= geometry.y < EXTENT:
                names.append((geometry, name))
        elif geometry.geom_type in ("LineString", "MultiLineString"):
            if kind not in LINE_CLASSES or properties.get("tunnel"):
                continue
            clipped = clip_by_rect(geometry, 0, 0, EXTENT, EXTENT)
            parts = [part for part in getattr(clipped, "geoms", [clipped]) if part.geom_type == "LineString"]
            if parts:
                record = {"id": identifier, "name": name_of(properties), "class": kind, "rank": 0}
                lines.append((record, [to_degrees(part, zoom, x, y) for part in parts if not part.is_empty]))
        elif kind not in IGNORED_AREAS:
            if not geometry.is_valid:
                geometry = make_valid(geometry)
            clipped = geometry.intersection(box(0, 0, EXTENT, EXTENT))
            if not clipped.is_empty:
                detail = properties.get("kind_detail") or (kind if kind != "water" else "lake")
                areas.append(({"id": identifier, "name": name_of(properties), "class": detail}, clipped))
    for point, name in names:
        for record, geometry in areas:
            if record["name"] is None and geometry.intersects(Point(point)):
                record["name"] = name
                break
    return lines, [(record, to_degrees(geometry, zoom, x, y)) for record, geometry in areas]
