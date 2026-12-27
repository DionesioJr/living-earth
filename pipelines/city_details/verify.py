# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import json
import math
import zlib
from collections import Counter
from pathlib import Path

from regions import DATA, REGIONS, output_path

MAXIMUM_BYTES = 80_000_000
NEAR_M = 60.0
KINDS = {
    "lamp", "arm", "lantern", "globe", "petal", "floodlight", "signal", "bench", "bus_stop", "statue", "bust",
    "rio_branco", "obelisk", "monument", "fountain", "crab", "crystal_column", "flagpole", "recife_sign",
    "water_stairs", "gate", "waste_bin", "gazebo", "bandstand", "playground", "gym", "sculpture", "goal",
    "goal_large", "hoop", "net", "baobab", "iron_fountain", "twin_arm", "stop_sign", "give_way_sign", "speed_sign",
    "road_sign", "speed_camera", "recycling_bin", "post_box", "bollard", "hydrant", "bike_rack", "stone_block",
}
EDGES = {"kerb", "rim", "fence", "wall"}
SECTIONS = ("floors", "quays", "roses", "bridges", "objects")
REPLACED_KINDS = {"lamp", "arm", "twin_arm", "lantern", "globe", "petal", "floodlight", "signal", "bus_stop"}
SAMPLES = {
    "recife": {
        "objects": (("rio_branco", (-34.87092, -8.06287)), ("recife_sign", (-34.87114, -8.06345)),
                    ("crystal_column", (-34.86918, -8.06398))),
        "rose": (-34.87125, -8.06314),
        "bridges": (("nassau", (-34.8755, -8.0640)), ("lattice", (-34.8824, -8.0634))),
        "squares": (("water", (-34.91937, -8.03465)), ("lawn", (-34.91937, -8.03465)),
                    ("walk_concrete", (-34.89910, -8.05671)), ("court", (-34.92764, -8.03846))),
        "square_objects": (("iron_fountain", (-34.89715, -8.05039)), ("bandstand", (-34.89910, -8.05671)),
                           ("baobab", (-34.87731, -8.06050)), ("playground", (-34.90415, -8.14135))),
    }
}


def metres(first: list, second: tuple) -> float:
    east = (first[0] - second[0]) * 111_320 * math.cos(math.radians(second[1]))
    return math.hypot(east, (first[1] - second[1]) * 110_574)


def items_of(folder: Path) -> Counter:
    found = Counter()
    for path in folder.glob("*/*.bin"):
        tile = json.loads(zlib.decompress(path.read_bytes()))
        for section in SECTIONS:
            found.update((path.parent.name, path.name, section, json.dumps(item, sort_keys=True))
                         for item in tile[section]
                         if section != "objects" or item["kind"] not in REPLACED_KINDS)
    return found


def lost_from(baseline: Path, folder: Path) -> list:
    before, after = items_of(baseline), items_of(folder)
    missing = before - after
    for section in SECTIONS:
        total = sum(count for key, count in before.items() if key[2] == section)
        lost = sum(count for key, count in missing.items() if key[2] == section)
        print(f"centro, {section}: {total} antes, {total - lost} mantidos")
    return [f"o centro perdeu {count} de {key[2]} no bloco {key[0]}/{key[1]}" for key, count in missing.items()]


def square_problems(tiles: list, wanted: dict) -> list:
    problems = []
    floors = [(floor["kind"], floor["rings"][0]) for tile in tiles for floor in tile["floors"]]
    for kind, point in wanted.get("squares", ()):
        if not any(name == kind and min(metres(p, point) for p in ring) <= 200 for name, ring in floors):
            problems.append(f"piso {kind} ausente perto de {point}")
    objects = [item for tile in tiles for item in tile["objects"]]
    for kind, point in wanted.get("square_objects", ()):
        if not any(item["kind"] == kind and metres(item["point"], point) <= 200 for item in objects):
            problems.append(f"{kind} ausente perto de {point}")
    edges = [edge for tile in tiles for edge in tile.get("edges", [])]
    problems += [f"borda desconhecida: {edge['kind']}" for edge in edges if edge["kind"] not in EDGES]
    if wanted and not edges:
        problems.append("sem meios-fios")
    return problems


def main() -> None:
    parser = argparse.ArgumentParser(description="Confere o centro e as praças da cidade em detalhe.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--baseline", type=Path, help="pasta city_details anterior, para conferir o centro")
    options = parser.parse_args()
    region = options.region
    folder = output_path(region)
    baseline = options.baseline or DATA / "regions" / region / "city_details"
    metadata = json.loads((folder / "metadata.json").read_text(encoding="utf-8"))
    heritage = json.loads((folder / "heritage.json").read_text(encoding="utf-8"))
    problems, objects, roses, bridges, tiles = [], [], [], [], []
    for path in folder.glob("*/*.bin"):
        tile = json.loads(zlib.decompress(path.read_bytes()))
        tiles.append(tile)
        objects += tile["objects"]
        roses += tile["roses"]
        bridges += [bridge for bridge in tile["bridges"] if bridge["home"]]
        for floor in tile["floors"]:
            if any(len(ring) < 3 for ring in floor["rings"]):
                problems.append(f"piso com menos de três pontos em {path.name}")
    west, south, east, north = metadata["bounds"]
    for item in objects:
        longitude, latitude = item["point"]
        if item["kind"] not in KINDS:
            problems.append(f"tipo desconhecido: {item['kind']}")
        if not (west - 0.001 <= longitude <= east + 0.001 and south - 0.001 <= latitude <= north + 0.001):
            problems.append(f"fora da área: {item['kind']}")
    wanted = SAMPLES.get(region, {})
    for kind, point in wanted.get("objects", ()):
        if not any(item["kind"] == kind and metres(item["point"], point) <= NEAR_M for item in objects):
            problems.append(f"{kind} ausente ou longe")
    if "rose" in wanted and not any(metres(rose["center"], wanted["rose"]) <= NEAR_M for rose in roses):
        problems.append("Rosa dos Ventos ausente ou longe")
    for style, point in wanted.get("bridges", ()):
        if not any(bridge["style"] == style and metres(bridge["axis"][0], point) <= 250 for bridge in bridges):
            problems.append(f"ponte {style} ausente ou longe")
    problems += square_problems(tiles, wanted)
    if baseline.resolve() != folder.resolve() and baseline.is_dir():
        problems += lost_from(baseline, folder)
    if region == "recife" and not heritage["zones"]:
        problems.append("sem perímetros de preservação")
    size = sum(path.stat().st_size for path in folder.rglob("*") if path.is_file())
    if size > MAXIMUM_BYTES:
        problems.append("os arquivos passam de 80 MB")
    print(f"{region}: {len(objects)} objetos, {len(bridges)} pontes, {len(roses)} rosa, {size / 1e6:.2f} MB, "
          f"dados de {metadata['data_timestamp']}")
    for problem in problems[:20]:
        print(f"FALHA: {problem}")
    if problems:
        raise SystemExit(f"{len(problems)} falhas")
    print("Verificação concluída sem falhas")


if __name__ == "__main__":
    main()
