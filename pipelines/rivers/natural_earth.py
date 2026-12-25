import zipfile
from collections import Counter
from collections.abc import Iterator
from datetime import datetime
from functools import cache
from hashlib import blake2b

import shapefile
from shapely.geometry import shape
from shapely.geometry.base import BaseGeometry

from datasets import NATURAL_EARTH_LAKES, NATURAL_EARTH_RIVERS, natural_earth_path

CLASSES = {
    "": "river",
    "River": "river",
    "River (Intermittent)": "intermittent_river",
    "Intermittent River": "intermittent_river",
    "Lake Centerline": "lake_centerline",
    "Canal": "canal",
    "Lake": "lake",
    "Lake (Intermittent)": "intermittent_lake",
    "Alkaline Lake": "alkaline_lake",
    "Reservoir": "reservoir",
}


def read_timestamp() -> str:
    dates = []
    for layer in NATURAL_EARTH_RIVERS + NATURAL_EARTH_LAKES:
        with zipfile.ZipFile(natural_earth_path(layer)) as archive:
            dates += [entry.date_time for entry in archive.infolist() if entry.filename.endswith(".dbf")]
    return datetime(*max(dates)).date().isoformat()


@cache
def shared_identifiers() -> set[int]:
    counts = Counter()
    for layer in NATURAL_EARTH_RIVERS + NATURAL_EARTH_LAKES:
        with shapefile.Reader(str(natural_earth_path(layer)), encoding="utf-8") as reader:
            counts.update(int(record["ne_id"]) for record in reader.iterRecords(fields=["ne_id"]))
    return {identifier for identifier, count in counts.items() if count > 1}


def unique_identifier(identifier: int, geometry: BaseGeometry) -> int:
    if identifier not in shared_identifiers():
        return identifier
    digest = blake2b(str(identifier).encode() + geometry.wkb, digest_size=6).digest()
    return 2**48 + int.from_bytes(digest)


def read_layer(layer: str) -> Iterator[tuple[dict, BaseGeometry]]:
    with shapefile.Reader(str(natural_earth_path(layer)), encoding="utf-8") as reader:
        for item in reader.iterShapeRecords():
            if item.shape.shapeType == shapefile.NULL:
                continue
            record = item.record.as_dict()
            geometry = shape(item.shape.__geo_interface__)
            properties = {
                "id": unique_identifier(int(record["ne_id"]), geometry),
                "name": record["name_pt"].strip() or record["name"].strip() or None,
                "class": CLASSES[record["featurecla"]],
                "rank": int(record["scalerank"]),
            }
            yield properties, geometry


def read_rivers() -> Iterator[tuple[dict, list[list[tuple[float, float]]]]]:
    for layer in NATURAL_EARTH_RIVERS:
        for properties, geometry in read_layer(layer):
            yield properties, [list(line.coords) for line in getattr(geometry, "geoms", [geometry])]


def read_areas() -> Iterator[tuple[dict, BaseGeometry]]:
    for layer in NATURAL_EARTH_LAKES:
        yield from read_layer(layer)
