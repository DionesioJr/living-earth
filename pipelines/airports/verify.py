# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "shapely>=2.1"]
# ///
import argparse
import json
import zlib
from collections import defaultdict

import numpy

from sources import REGIONS, metres_per_degree, output_path, read_runway_sizes

MAIN_RUNWAYS = {"recife": ("SBRF", "18/36"), "fernando_de_noronha": ("SBFN", "12/30")}
LENGTH_TOLERANCE = 0.03
WIDTH_TOLERANCE_M = 1.0
AREA_TOLERANCE = 0.02


def triangle_areas(corners: numpy.ndarray) -> numpy.ndarray:
    first, second = corners[:, 1] - corners[:, 0], corners[:, 2] - corners[:, 0]
    return numpy.abs(first[:, 0] * second[:, 1] - first[:, 1] * second[:, 0]) / 2


def read_areas(region: str) -> dict[str, numpy.ndarray]:
    groups = defaultdict(list)
    for path in output_path(region).glob("*/*.bin"):
        for area in json.loads(zlib.decompress(path.read_bytes()))["areas"]:
            groups[area["kind"]].append(numpy.array(area["triangles"]).reshape(-1, 3, 2))
    return {kind: numpy.concatenate(parts) for kind, parts in groups.items()}


def main() -> None:
    parser = argparse.ArgumentParser(description="Confere pistas e pátios publicados.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    metadata = json.loads((output_path(region) / "metadata.json").read_text(encoding="utf-8"))
    if region not in MAIN_RUNWAYS:
        print(f"{region}: {len(metadata['runways'])} pistas na fonte, sem cadastro de referência a comparar.")
        return
    airport, name = MAIN_RUNWAYS[region]
    runway = next(run for run in metadata["runways"] if (run["airport"], run["name"]) == (airport, name))
    length, width = read_runway_sizes()[airport, name]
    areas = read_areas(region)
    scale = numpy.array(metres_per_degree(sum(REGIONS[region][1::2]) / 2))
    square_metres = {kind: float(triangle_areas(corners * scale).sum()) for kind, corners in areas.items()}
    west, south, east, north = REGIONS[region]
    corners = numpy.concatenate(list(areas.values())).reshape(-1, 2)
    checks = {
        f"comprimento {runway['length_m']} m, cadastro {length:.0f} m": abs(runway["length_m"] / length - 1)
        <= LENGTH_TOLERANCE,
        f"largura {runway['width_m']} m, cadastro {width:.0f} m": abs(runway["width_m"] - width) <= WIDTH_TOLERANCE_M,
        f"área asfaltada de pista {square_metres['runway']:.0f} m²": square_metres["runway"]
        >= runway["length_m"] * runway["width_m"] * (1 - AREA_TOLERANCE),
        "pistas de táxi e pátios presentes": square_metres.get("taxiway", 0) > 0 and square_metres.get("apron", 0) > 0,
        "pintura presente": square_metres.get("white", 0) > 0 and square_metres.get("yellow", 0) > 0,
        "tudo dentro da região": bool(
            ((corners >= (west - 0.02, south - 0.02)) & (corners <= (east + 0.02, north + 0.02))).all()
        ),
    }
    print(region, {kind: round(value) for kind, value in square_metres.items()})
    for text, passed in checks.items():
        print(f"  {'certo' if passed else 'ERRADO'}: {text}")
    if not all(checks.values()):
        raise SystemExit("Verificação com falhas.")
    print("Verificação concluída sem falhas.")


if __name__ == "__main__":
    main()
