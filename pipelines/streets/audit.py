# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2", "numpy>=2"]
# ///
import argparse
import csv
import json
import resource
import time
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import audit_paths
import checklist
from audit_absent import absent_city_streets
from audit_context import check_missing, check_rail, check_sidewalk, check_surface, check_terrain, check_water
from audit_obstacles import check_buildings, check_objects, check_palms, check_trees, check_width
from audit_report import key_of, text_report, write_checklist, write_ring
from audit_rules import grade, problem
from audit_sources import read_city_segments, read_osm_points, read_street_ways
from audit_tiles import Network, Store, read_pieces, tile_of
from geometry import Projection


def read_rows(path: Path) -> list[dict]:
    with path.open(encoding="utf-8-sig", newline="") as content:
        return list(csv.DictReader(content, delimiter=";"))


def drawn_share(identities: list, network, tags_of: dict) -> float:
    total = sum(tags_of[identity]["length_m"] for identity in identities) or 1.0
    absent = sum(tags_of[identity]["length_m"] for identity in identities if identity not in network.by_way)
    return absent / total


class Audit:
    def __init__(self, projection):
        self.projection = projection
        self.members, self.tags_of = read_street_ways()
        self.network = Network(read_pieces(projection))
        self.store = Store(projection)
        self.points, self.sidewalks = read_osm_points(projection)
        self.city = read_city_segments(projection)

    def street(self, row: dict) -> dict:
        key = key_of(row)
        identities = self.members.get(key, [])
        pieces = [piece for identity in identities for piece in self.network.by_way.get(identity, [])]
        result = {"ring": int(row["Anel (km)"]), "distance_km": float(row["Distância (km)"].replace(",", ".")),
                  "name": key[0], "neighbourhood": key[1], "municipality": key[2],
                  "lat": float(row["Latitude"]), "lon": float(row["Longitude"]), "way_ids": identities}
        found = [problem("street_not_drawn", drawn_share(identities, self.network, self.tags_of))]
        measures = {"length_m": round(sum(piece.line.length for piece in pieces))}
        if pieces:
            found += self.checks(key[0], pieces, set(identities), measures)
        problems = sorted((item for item in found if item), key=lambda item: -item["penalty"])
        return result | {"grade": grade(problems), "problems": problems, "measures": measures}

    def checks(self, name: str, pieces: list, way_ids: set, measures: dict) -> list:
        found = []
        for problems, measured in (
            check_buildings(pieces, self.store),
            check_width(pieces, self.tags_of, self.store),
            check_surface(pieces, name, self.city, self.projection),
            check_sidewalk(pieces, self.tags_of, self.sidewalks),
            check_terrain(pieces, self.store),
            check_missing(pieces, way_ids, self.network, self.store, self.points),
        ):
            found += problems
            measures |= measured
        found += check_objects(pieces, way_ids, self.network, self.store)
        found += check_trees(pieces, self.store)
        found += check_palms(pieces, way_ids, self.network, self.store)
        found += check_water(pieces, self.store)
        found += check_rail(pieces, self.store, self.points)
        return found


def spatial_order(row: dict) -> tuple:
    return tile_of(float(row["Longitude"]), float(row["Latitude"]))


def local_projection() -> Projection:
    longitude, latitude = checklist.CENTRE
    return Projection((longitude - 0.3, latitude - 0.3, longitude + 0.3, latitude + 0.3))


def measure(rings: list, checklist_path: Path, output: Path) -> None:
    started = time.monotonic()
    audit = Audit(local_projection())
    by_ring = defaultdict(list)
    for row in read_rows(checklist_path):
        by_ring[int(row["Anel (km)"])].append(row)
    for ring in rings:
        streets = [audit.street(row) for row in sorted(by_ring[ring], key=spatial_order)]
        streets.sort(key=lambda street: street["distance_km"])
        write_ring(output / "rings", ring, streets)
        memory = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024
        print(f"anel {ring}: {len(streets)} ruas, {time.monotonic() - started:.0f} s, pico de {memory:.0f} MB",
              flush=True)


def summarise(checklist_path: Path, output: Path) -> None:
    results = []
    for path in sorted((output / "rings").glob("ring_*.json")):
        for street in json.loads(path.read_text(encoding="utf-8"))["streets"]:
            street.pop("way_ids")
            street.pop("measures")
            street["problems"] = [{key: value for key, value in item.items() if key != "items"}
                                  for item in street["problems"]]
            results.append(street)
    keyed = {(result["name"], result["neighbourhood"], result["municipality"]): result for result in results}
    unaudited = write_checklist(checklist_path, output / "street_checklist.csv", keyed)
    absent = absent_city_streets(local_projection())
    (output / "city_streets_absent.json").write_text(
        json.dumps(absent, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    (output / "report.txt").write_text(text_report(results, absent), encoding="utf-8")
    print(f"{len(results)} ruas no relatório, {unaudited} linhas sem resultado, {len(absent)} vias ausentes")


def main() -> None:
    parser = argparse.ArgumentParser(description="Confere cada rua com o que os dados abertos permitem provar.")
    parser.add_argument("--checklist", type=Path, default=checklist.CHECKLIST)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--rings", type=int, nargs="*", help="anéis a medir (padrão: todos)")
    parser.add_argument("--processes", type=int, choices=(1, 2), default=1)
    parser.add_argument("--report-only", action="store_true", help="só junta os anéis já medidos")
    options = parser.parse_args()
    started = time.monotonic()
    options.output.mkdir(parents=True, exist_ok=True)
    if not options.report_only:
        rings = options.rings or sorted({int(row["Anel (km)"]) for row in read_rows(options.checklist)})
        parts = [rings[number::options.processes] for number in range(options.processes)]
        if options.processes == 1:
            measure(rings, options.checklist, options.output)
        else:
            with ProcessPoolExecutor(options.processes) as pool:
                list(pool.map(measure, parts, [options.checklist] * 2, [options.output] * 2))
    summarise(options.checklist, options.output)
    print(f"{time.monotonic() - started:.0f} s")


if __name__ == "__main__":
    main()
