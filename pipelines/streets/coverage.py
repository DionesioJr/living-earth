# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely>=2"]
# ///
import argparse
import json
import os
from collections import defaultdict
from pathlib import Path

from openstreetmap import read_features
from regions import DATA, REGIONS, output_path, source_path
from shapely import STRtree
from shapely.geometry import Point, shape
from surfaces import CATEGORIES, estimate_surfaces, length_of, middle_of

PLACES = Path(os.environ.get("EARTH_PLACES_SOURCE", DATA / "source/places/search"))
COAST_DEGREES = 0.02


class Municipalities:
    def __init__(self):
        names = {str(item["id"]): item["nome"] for item in json.loads((PLACES / "ibge_municipalities.json").read_text(encoding="utf-8"))}
        features = json.loads((PLACES / "ibge_boundaries.geojson").read_text(encoding="utf-8"))["features"]
        self.names = [names[feature["properties"]["codarea"]] for feature in features]
        self.tree = STRtree([shape(feature["geometry"]) for feature in features])

    def of(self, point: tuple[float, float]) -> str:
        place = Point(point)
        found = self.tree.query(place, predicate="intersects")
        if not len(found):
            found = self.tree.query_nearest(place, max_distance=COAST_DEGREES)
        return self.names[found[0]] if len(found) else "fora do Brasil"


def empty_total() -> dict:
    return {"km": 0.0, "with_surface_km": 0.0, "estimated_km": 0.0, "by_surface_km": defaultdict(float), "estimated_by_surface_km": defaultdict(float)}


def add(total: dict, street: dict, km: float) -> None:
    marks = street["marks"]
    total["km"] += km
    category = CATEGORIES.get(marks.get("surface"), "outros" if "surface" in marks else None)
    if marks.get("surface_estimated"):
        total["estimated_km"] += km
        total["estimated_by_surface_km"][category] += km
    elif category:
        total["with_surface_km"] += km
        total["by_surface_km"][category] += km


def rounded(totals: dict) -> dict:
    return {
        name: {key: {surface: round(km, 1) for surface, km in value.items()} if key.endswith("by_surface_km") else round(value, 1) for key, value in total.items()}
        for name, total in sorted(totals.items(), key=lambda item: -item[1]["km"])
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Mede quanto das ruas tem o tipo de piso na fonte.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    west, south, east, north = REGIONS[region]
    streets, places = [], []
    for kind, feature in read_features(source_path(region)):
        (streets if kind == "streets" else places).append(feature)
    estimate_surfaces(streets, places)
    municipalities = Municipalities()
    by_class, by_municipality, whole = defaultdict(empty_total), defaultdict(empty_total), empty_total()
    for street in streets:
        point = middle_of(street["points"])
        if not (west <= point[0] <= east and south <= point[1] <= north):
            continue
        km = length_of(street["points"]) / 1000
        for total in (by_class[street["class"]], by_municipality[municipalities.of(point)], whole):
            add(total, street, km)
    report = {"total": rounded({"total": whole})["total"], "by_class": rounded(by_class), "by_municipality": rounded(by_municipality)}
    output = output_path(region) / "coverage.json"
    output.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    for title, rows in (("Total", {"total": report["total"]}), ("Classe", report["by_class"]), ("Município", report["by_municipality"])):
        print(f"\n{title}: km, com piso na fonte (%), estimado")
        for name, total in list(rows.items())[:25]:
            share = 100 * total["with_surface_km"] / max(total["km"], 0.1)
            print(f"  {name}: {total['km']}, {total['with_surface_km']} ({share:.0f}%), {total['estimated_km']}")


if __name__ == "__main__":
    main()
