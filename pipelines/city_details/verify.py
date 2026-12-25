# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import json
import math
import zlib

from regions import REGIONS, output_path

MAXIMUM_BYTES = 150_000_000
NEAR_M = 60.0
KINDS = {
    "lamp", "arm", "lantern", "globe", "petal", "floodlight", "signal", "bench", "bus_stop", "statue", "bust",
    "rio_branco", "obelisk", "monument", "fountain", "crab", "crystal_column", "flagpole", "recife_sign",
    "water_stairs",
}
SAMPLES = {
    "recife": {
        "objects": (("rio_branco", (-34.87092, -8.06287)), ("recife_sign", (-34.87114, -8.06345)),
                    ("crystal_column", (-34.86918, -8.06398))),
        "rose": (-34.87125, -8.06314),
        "bridges": (("nassau", (-34.8755, -8.0640)), ("lattice", (-34.8824, -8.0634))),
    }
}


def metres(first: list, second: tuple) -> float:
    east = (first[0] - second[0]) * 111_320 * math.cos(math.radians(second[1]))
    return math.hypot(east, (first[1] - second[1]) * 110_574)


def main() -> None:
    parser = argparse.ArgumentParser(description="Confere o centro da cidade em detalhe.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    folder = output_path(region)
    metadata = json.loads((folder / "metadata.json").read_text(encoding="utf-8"))
    heritage = json.loads((folder / "heritage.json").read_text(encoding="utf-8"))
    west, south, east, north = REGIONS[region]
    problems, objects, roses, bridges = [], [], [], []
    for path in folder.glob("*/*.bin"):
        tile = json.loads(zlib.decompress(path.read_bytes()))
        objects += tile["objects"]
        roses += tile["roses"]
        bridges += [bridge for bridge in tile["bridges"] if bridge["home"]]
        for floor in tile["floors"]:
            if any(len(ring) < 3 for ring in floor["rings"]):
                problems.append(f"piso com menos de três pontos em {path.name}")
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
    if not heritage["zones"]:
        problems.append("sem perímetros de preservação")
    size = sum(path.stat().st_size for path in folder.rglob("*") if path.is_file())
    if size > MAXIMUM_BYTES:
        problems.append("os arquivos passam de 150 MB")
    print(f"{region}: {len(objects)} objetos, {len(bridges)} pontes, {len(roses)} rosa, {size / 1e6:.2f} MB, "
          f"dados de {metadata['data_timestamp']}")
    for problem in problems[:20]:
        print(f"FALHA: {problem}")
    if problems:
        raise SystemExit(f"{len(problems)} falhas")
    print("Verificação concluída sem falhas")


if __name__ == "__main__":
    main()
