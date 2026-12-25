import json
import zipfile
from collections.abc import Iterator
from pathlib import Path

import duckdb

CITY_MEMBER = "Edificacoes 3D.geojson"
FEATURE_PREFIX = b'{ "type": "Feature"'
BATCH_ROWS = 8_000
COLUMNS = "id, geometry, subtype, class, name, height, num_floors, min_height, sources"


def read_city(path: Path) -> Iterator[tuple[dict, list]]:
    with zipfile.ZipFile(path) as archive, archive.open(CITY_MEMBER) as content:
        for line in content:
            if not line.startswith(FEATURE_PREFIX):
                continue
            feature = json.loads(line.rstrip().rstrip(b","))
            if feature["geometry"]:
                yield feature["properties"], feature["geometry"]["coordinates"]


def read_overture(path: Path) -> Iterator[list[dict]]:
    connection = duckdb.connect()
    connection.execute("SET memory_limit='200MB'; SET threads=1; SET enable_geoparquet_conversion=false")
    cursor = connection.execute(f"SELECT {COLUMNS} FROM read_parquet('{path.as_posix()}')")
    names = [column[0] for column in cursor.description]
    while rows := cursor.fetchmany(BATCH_ROWS):
        yield [dict(zip(names, row)) for row in rows]


def dataset_of(sources: list[dict], property_name: str) -> str:
    by_property = {entry["property"]: entry["dataset"] for entry in sources if entry}
    return by_property.get(property_name) or by_property[""]
