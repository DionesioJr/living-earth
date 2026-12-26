# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.2.0"]
# ///
import csv
import gzip
import math
import sys
from collections import Counter
from pathlib import Path
from xml.etree import ElementTree

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "landmarks"))

from areas import Areas
from distances import metres
from regions import settlements_path

CENTRE = (-34.87107, -8.06318)
RADIUS_M = 20_000
CHECKLIST = Path(__file__).resolve().parents[2] / "street_checklist.csv"
MAIN_CLASSES = ("motorway", "trunk", "primary", "secondary", "tertiary")
CLASSES = {
    *MAIN_CLASSES, *(f"{name}_link" for name in MAIN_CLASSES),
    "unclassified", "residential", "living_street", "pedestrian", "service",
}
HEADER = [
    "Anel (km)", "Distância (km)", "Rua", "Bairro", "Município", "Extensão (m)", "Latitude", "Longitude",
    "Situação", "Conferida em", "Diferenças",
]
KEY = slice(2, 5)
PROGRESS = slice(8, 11)
NOT_CHECKED = ["A conferir", "", ""]


def read_ways(region: str):
    with gzip.open(settlements_path(region)) as content:
        events = ElementTree.iterparse(content, events=("start", "end"))
        _, root = next(events)
        for event, way in events:
            if event == "start" or way.tag != "way":
                continue
            tags = {tag.get("k"): tag.get("v") for tag in way.iter("tag")}
            points = [(float(node.get("lon")), float(node.get("lat"))) for node in way.iter("nd") if node.get("lat")]
            if tags.get("highway") in CLASSES and tags.get("name") and len(points) > 1:
                yield tags["name"], points
            root.clear()


def read_streets(region: str) -> dict[tuple, dict]:
    areas, streets = Areas(region), {}
    for name, points in read_ways(region):
        nearest = min(points, key=lambda point: metres(point, CENTRE))
        distance = metres(nearest, CENTRE)
        if distance > RADIUS_M:
            continue
        middle = points[len(points) // 2]
        municipality = areas.municipality(middle) or ""
        described = areas.describe(middle, municipality)
        neighbourhood = described.rsplit(", ", 1)[0] if ", " in described else ""
        street = streets.setdefault((name, neighbourhood, municipality), {"distance": distance, "point": nearest, "length": 0})
        street["length"] += sum(metres(start, end) for start, end in zip(points, points[1:]))
        if distance < street["distance"]:
            street.update(distance=distance, point=nearest)
    return streets


def read_progress() -> dict[tuple, list[str]]:
    if not CHECKLIST.exists():
        return {}
    with CHECKLIST.open(encoding="utf-8-sig", newline="") as file:
        return {tuple(row[KEY]): row[PROGRESS] for row in list(csv.reader(file, delimiter=";"))[1:]}


def main() -> None:
    progress = read_progress()
    streets = sorted(read_streets("recife").items(), key=lambda item: item[1]["distance"])
    with CHECKLIST.open("w", encoding="utf-8-sig", newline="") as file:
        writer = csv.writer(file, delimiter=";")
        writer.writerow(HEADER)
        for key, street in streets:
            kilometres = street["distance"] / 1000
            longitude, latitude = street["point"]
            writer.writerow([
                math.floor(kilometres) + 1, f"{kilometres:.2f}".replace(".", ","), *key, round(street["length"]),
                f"{latitude:.5f}", f"{longitude:.5f}", *progress.get(key, NOT_CHECKED),
            ])
    rings = Counter(math.floor(street["distance"] / 1000) + 1 for _, street in streets)
    print(f"{len(streets)} ruas em {len({key[1:] for key, _ in streets})} bairros")
    print(", ".join(f"{ring} km: {count}" for ring, count in sorted(rings.items())))


if __name__ == "__main__":
    main()
