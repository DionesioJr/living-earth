import zipfile
from collections.abc import Iterator
from datetime import date

import shapefile

from sources import NATURAL_EARTH_LAYERS, natural_earth_path


def read_records(layer: str) -> Iterator[dict]:
    with shapefile.Reader(str(natural_earth_path(layer)), encoding="utf-8") as reader:
        for record in reader.iterRecords():
            yield {key.lower(): value for key, value in record.as_dict().items()}


def read_features(layer: str) -> Iterator[tuple[dict, dict]]:
    with shapefile.Reader(str(natural_earth_path(layer)), encoding="utf-8") as reader:
        for item in reader.iterShapeRecords():
            record = {key.lower(): value for key, value in item.record.as_dict().items()}
            yield record, item.shape.__geo_interface__


def read_wikidata_identifiers() -> set[str]:
    return {record["wikidataid"] for layer in NATURAL_EARTH_LAYERS for record in read_records(layer)} - {"", None}


def read_timestamp() -> str:
    dates = []
    for layer in NATURAL_EARTH_LAYERS:
        with zipfile.ZipFile(natural_earth_path(layer)) as archive:
            dates += [entry.date_time[:3] for entry in archive.infolist() if entry.filename.endswith(".dbf")]
    return date(*max(dates)).isoformat()
