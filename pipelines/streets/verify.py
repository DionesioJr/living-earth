# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "shapely==2.1.2"]
# ///
import argparse
import json
import zlib
from collections import Counter, defaultdict
from itertools import combinations, pairwise
from pathlib import Path

from build import DUPLICATE_PLACE_METRES, PLACE_PRIORITY
from geography import Point, distance
from openstreetmap import read_features
from regions import REGIONS, output_path, source_path

TILE_DEGREES = 180 / 2**14
ROUNDING_DEGREES = 1e-7
LENGTH_TOLERANCE_METRES = 0.05
NAMED_STREETS = {
    "recife": ("Avenida Boa Viagem", "Avenida Conde da Boa Vista", "Avenida Governador Agamenon Magalhães"),
    "fernando_de_noronha": ("BR-363", "Rodovia Miguel Arraes de Alencar"),
    "rio_de_janeiro": ("Avenida Atlântica", "Avenida Rio Branco", "Avenida Presidente Vargas"),
}
CROSSINGS = {
    "recife": (
        ("Avenida Conde da Boa Vista", "Rua da Aurora", (-34.8815, -8.0630)),
        ("Avenida Conde da Boa Vista", "Rua do Hospício", (-34.8855, -8.0615)),
        ("Avenida Boa Viagem", "Rua Bruno Veloso", (-34.8960, -8.1230)),
    ),
    "fernando_de_noronha": (),
}
AIRPORTS = {
    "recife": ("Guararapes", (-34.9236, -8.1264)),
    "fernando_de_noronha": ("Noronha", (-32.4233, -3.8549)),
    "rio_de_janeiro": ("Santos Dumont", (-43.1631, -22.9105)),
}


REFINED_CHECKS = ("vias com comprimento perdido", "vias com marcação diferente da fonte", "pontas soltas no recorte")


def length_inside(start: Point, end: Point, bounds: tuple[float, float, float, float]) -> float:
    west, south, east, north = bounds
    if all(west <= x <= east and south <= y <= north for x, y in (start, end)):
        return distance(start, end)
    enter, leave = 0.0, 1.0
    for origin, target, low, high in ((start[0], end[0], west, east), (start[1], end[1], south, north)):
        if origin == target:
            if not low <= origin <= high:
                return 0.0
            continue
        near, far = sorted(((low - origin) / (target - origin), (high - origin) / (target - origin)))
        enter, leave = max(enter, near), min(leave, far)
    if enter >= leave:
        return 0.0
    clipped = [
        (start[0] + (end[0] - start[0]) * fraction, start[1] + (end[1] - start[1]) * fraction)
        for fraction in (enter, leave)
    ]
    return distance(*clipped)


def is_on_bounds(point: Point, bounds: tuple[float, float, float, float]) -> bool:
    west, south, east, north = bounds
    return min(abs(point[0] - west), abs(point[0] - east), abs(point[1] - south), abs(point[1] - north)) < 2e-7


def is_in_tile(point: Point, x: int, y: int) -> bool:
    column, row = (point[0] + 180) / TILE_DEGREES - x, (90 - point[1]) / TILE_DEGREES - y
    margin = ROUNDING_DEGREES / TILE_DEGREES
    return -margin <= column <= 1 + margin and -margin <= row <= 1 + margin


def without_start(marks: dict) -> dict:
    kept = {key: value for key, value in marks.items() if key != "paint_from_m"}
    return kept | {"painted": "paint_from_m" in marks}


def differs(published: dict, source: dict) -> bool:
    ignored = {"outskirts"}
    if published.get("surface_estimated"):
        ignored |= {"surface", "surface_estimated", "painted"}
    return any(published.get(key) != source.get(key) for key in (published.keys() | source.keys()) - ignored)


class Published:
    def __init__(self, output: Path, tracked_names: set[str]):
        self.lengths = defaultdict(float)
        self.class_lengths = Counter()
        self.piece_ends = defaultdict(Counter)
        self.named_points = defaultdict(set)
        self.name_lengths = Counter()
        self.places = {}
        self.marks = {}
        self.tiles = self.pieces = self.outside = self.empty = 0
        for path in output.glob("*/*.bin"):
            x, y = int(path.parent.name), int(path.stem)
            tile = json.loads(zlib.decompress(path.read_bytes()))
            self.tiles += 1
            self.empty += not (tile["streets"] or tile["places"])
            for street in tile["streets"]:
                self.add_street(street, x, y, tracked_names)
            for place in tile["places"]:
                self.outside += not is_in_tile(place["point"], x, y)
                self.places[place["kind"], place["id"]] = place

    def add_street(self, street: dict, x: int, y: int, tracked_names: set[str]) -> None:
        points = [tuple(point) for point in street["points"]]
        length = sum(distance(*segment) for segment in pairwise(points))
        self.pieces += 1
        self.marks[street["id"]] = without_start(street.get("marks", {}))
        self.outside += sum(not is_in_tile(point, x, y) for point in points)
        self.lengths[street["id"]] += length
        self.class_lengths[street["class"]] += length
        self.piece_ends[street["id"]].update((points[0], points[-1]))
        if street["name"] in tracked_names:
            self.named_points[street["name"]].update(points)
            self.name_lengths[street["name"]] += length


def is_represented(place: dict, namesakes: list[dict]) -> bool:
    return any(
        distance(place["point"], other["point"]) < DUPLICATE_PLACE_METRES
        and PLACE_PRIORITY.index(other["kind"]) <= PLACE_PRIORITY.index(place["kind"])
        for other in namesakes
    )


def check_places(source: list[dict], published: dict[tuple[str, int], dict]) -> dict[str, int]:
    by_name = defaultdict(list)
    for place in published.values():
        by_name[place["name"]].append(place)
    sources = {(place["kind"], place["id"]): place for place in source}
    removed = [place for key, place in sources.items() if key not in published]
    print(f"Lugares: {len(published)} de {len(source)}, {len(removed)} repetidos retirados")
    return {
        "lugares perdidos": sum(not is_represented(place, by_name[place["name"]]) for place in removed),
        "lugares diferentes da fonte": sum(
            place["name"] != sources[key]["name"] or tuple(place["point"]) != sources[key]["point"]
            for key, place in published.items()
        ),
        "lugares repetidos": sum(
            distance(first["point"], second["point"]) < DUPLICATE_PLACE_METRES
            for namesakes in by_name.values()
            for first, second in combinations(namesakes, 2)
        ),
    }


def verify(region: str) -> bool:
    bounds, output = REGIONS[region], output_path(region)
    metadata = json.loads((output / "metadata.json").read_text())
    expected_names, crossings = NAMED_STREETS.get(region, ()), CROSSINGS.get(region, ())
    tracked = {*expected_names, *(name for first, second, _ in crossings for name in (first, second))}
    published = Published(output, tracked)
    print(f"{region}: {published.tiles} blocos, {published.pieces} trechos, dados de {metadata['data_timestamp']}")

    source_lengths, source_counts, whole = Counter(), Counter(), 0.0
    named = lost = loose = wrong_marks = 0
    tagged = Counter()
    source_places = []
    worst = 0.0
    for kind, feature in read_features(source_path(region)):
        if kind == "places":
            west, south, east, north = bounds
            if west <= feature["point"][0] <= east and south <= feature["point"][1] <= north:
                source_places.append(feature)
            continue
        points = feature["points"]
        length = sum(length_inside(*segment, bounds) for segment in pairwise(points))
        whole += sum(distance(*segment) for segment in pairwise(points))
        source_lengths[feature["class"]] += length
        source_counts[feature["class"]] += 1
        named += feature["name"] is not None
        tagged.update(without_start(feature["marks"]).keys() - {"painted"})
        tagged.update(["painted"] if "paint_from_m" in feature["marks"] else [])
        if feature["id"] in published.marks:
            wrong_marks += differs(published.marks[feature["id"]], without_start(feature["marks"]))
        difference = abs(length - published.lengths.get(feature["id"], 0.0))
        worst = max(worst, difference)
        lost += difference > LENGTH_TOLERANCE_METRES
        ends = {points[0], points[-1]}
        loose += sum(
            count == 1 and end not in ends and not is_on_bounds(end, bounds)
            for end, count in published.piece_ends[feature["id"]].items()
        )

    print(f"{'classe':<16}{'vias':>8}{'antes (km)':>13}{'depois (km)':>13}")
    for name, length in source_lengths.most_common():
        print(f"{name:<16}{source_counts[name]:>8}{length / 1e3:>13.3f}{published.class_lengths[name] / 1e3:>13.3f}")
    before, after = source_lengths.total(), published.class_lengths.total()
    print(f"{'total':<16}{source_counts.total():>8}{before / 1e3:>13.3f}{after / 1e3:>13.3f}")
    print(f"Diferença total {after - before:+.3f} m, maior diferença por via {worst * 1e3:.2f} mm")
    print(f"Comprimento das vias inteiras, com o que sai da região: {whole / 1e3:.3f} km")
    print(f"Vias com nome: {named} de {source_counts.total()}")
    print(f"Vias com marcação de dados: {dict(tagged)}")
    print(f"Tipos de lugar: {dict(Counter(kind for kind, _ in published.places))}")

    checks = {
        "vias com comprimento perdido": lost,
        "vias com marcação diferente da fonte": wrong_marks,
        "pontas soltas no recorte": loose,
        "pontos fora do bloco": published.outside,
        "blocos vazios": published.empty,
        **check_places(source_places, published.places),
        "classes divergentes": len(set(metadata["classes"]) ^ set(published.class_lengths)),
    }
    if metadata.get("refinement"):
        for name in REFINED_CHECKS:
            checks.pop(name)
        checks["comprimento total mudou demais com o ajuste às fachadas"] = int(abs(after / before - 1) > 0.01)
    for name in NAMED_STREETS.get(region, ()):
        print(f"{name}: {published.name_lengths[name] / 1e3:.2f} km")
        checks[f"{name} ausente"] = int(not published.name_lengths[name])
    for first, second, expected in crossings:
        shared = published.named_points[first] & published.named_points[second]
        checks[f"{first} x {second} ausente"] = int(not shared)
        if shared:
            nearest = min(shared, key=lambda point: distance(point, expected))
            print(f"{first} x {second}: {nearest}, a {distance(nearest, expected):.0f} m do esperado")
    airport, expected = AIRPORTS.get(region, (None, None))
    found = [
        place for (kind, _), place in published.places.items()
        if airport and kind == "aerodrome" and airport in place["name"]
    ]
    checks["aeroporto ausente"] = int(bool(airport) and not found)
    for place in found:
        print(f"{place['name']}: {place['point']}, a {distance(place['point'], expected):.0f} m do esperado")
    failures = {name: count for name, count in checks.items() if count}
    print(f"Falhas: {failures or 'nenhuma'}", flush=True)
    return not failures


def main() -> None:
    parser = argparse.ArgumentParser(description="Verifica os blocos de ruas publicados.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    if not verify(parser.parse_args().region):
        raise SystemExit("Verificação com falhas.")


if __name__ == "__main__":
    main()
