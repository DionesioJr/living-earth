# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import json
import math
from pathlib import Path

from church_shapes import GLASS, cross, drum, front_opening, gable, side_opening
from parts import box, loft

ATTRIBUTION = (
    "Igreja Matriz de São José (São José do Egito): forma e cores estimadas a partir da foto \"Igreja Católica - "
    "Catholic Church\", de Ivandro batista de queiroz (CC BY 3.0, 2011, Wikimedia Commons); alturas estimadas; "
    "contorno Overture Maps"
)
OUTLINE_ID = "4e562265-3531-4767-841a-1ff17a4beaf9"
ANCHOR = [-37.2741845, -7.479847]
HEADING = 214.0

OCHRE, WHITE, DOOR, ROOF = "#c2933f", "#eee9da", "#d6d0ac", "#a4563a"
STEP, COVER, METAL = "#bdb9ae", "#7c4c2e", "#c8c8c0"
BASE, FOOTING = 1.4, 4.0
PILASTERS = (-10.6, -6.5, -2.2, 2.2, 6.5, 10.6)
BAYS = (-8.55, -4.35, 0.0, 4.35, 8.55)


def up(z: float) -> float:
    return round(BASE + z, 2)


def octagon(u: float, v: float, radius: float) -> list:
    return [[round(u + radius * math.cos(math.radians(22.5 + 45 * i)), 2),
             round(v + radius * math.sin(math.radians(22.5 + 45 * i)), 2)] for i in range(8)]


def octagonal(u: float, v: float, radius: float, top_radius: float, z: tuple, color: str, **options) -> dict:
    top = [[x, y, z[1]] for x, y in octagon(u, v, top_radius)]
    return loft(octagon(u, v, radius), z[0], top, color, **options)


def churchyard() -> list:
    found = [box((-21, 20.6), (-10.9, 10.9), (-FOOTING, BASE), STEP, solid=True)]
    for index in range(7):
        height = round(BASE - index * 0.2, 2)
        found.append(box((20.6 + index * 0.5, 21.1 + index * 0.5), (-10.9, 10.9), (-FOOTING, height), STEP, reach="middle"))
    return found


def nave() -> list:
    found = [
        box((-21, 19), (-9.6, 9.6), (up(0), up(9.4)), OCHRE, solid=True),
        box((-21.1, 19), (-9.75, 9.75), (up(9.4), up(9.8)), WHITE),
        gable((-21.2, 19), (-10.0, 10.0), up(9.8), up(13.4), ROOF),
    ]
    for side in (-1, 1):
        for index in range(6):
            u = -17.0 + index * 6.2
            found += side_opening(side * 9.6, side, u, 1.4, up(2.0), up(5.4), up(6.6), WHITE, DOOR)
    return found


def facade() -> list:
    found = [
        box((19, 19.8), (-10.8, 10.8), (up(0), up(10.6)), OCHRE, solid=True),
        box((19, 19.8), (-6.6, 6.6), (up(10.6), up(11.6)), OCHRE),
        box((19.1, 20.0), (-10.95, 10.95), (up(6.9), up(7.2)), WHITE),
        box((19.1, 20.0), (-10.95, 10.95), (up(10.4), up(10.75)), WHITE),
        box((19.1, 20.0), (-6.75, 6.75), (up(11.6), up(11.9)), WHITE),
        gable((19.1, 19.7), (-6.6, 6.6), up(11.9), up(15.4), WHITE),
        gable((19.6, 19.85), (-5.8, 5.8), up(11.95), up(14.9), OCHRE),
    ]
    for v in PILASTERS:
        height = 11.6 if abs(v) <= 6.6 else 10.6
        found.append(box((19.8, 20.05), (v - 0.28, v + 0.28), (up(0), up(height)), WHITE, reach="middle"))
        found.append(box((19.3, 19.9), (v - 0.25, v + 0.25), (up(height), up(height + 1.1)), WHITE))
        found.append(drum(19.6, v, (0.3, 0.02), (up(height + 1.1), up(height + 2.6)), WHITE, 4))
    for v in BAYS:
        outer = abs(v) > 6
        found += front_opening(19.8, v, 2.2 if outer else 2.6, up(0), up(4.4), up(5.9), WHITE, DOOR)
        for offset in (-0.45, 0.45):
            found += front_opening(19.8, v + offset, 0.75, up(7.5), up(9.0), up(9.8), WHITE, GLASS, "glass")
    found.append(box((19.86, 19.9), (-0.85, 0.85), (up(12.1), up(13.8)), WHITE, reach="middle"))
    found.append(box((19.9, 19.93), (-0.6, 0.6), (up(12.35), up(13.55)), "#3f6a55", reach="middle"))
    return found


def tower() -> list:
    u = 17.4
    found = [
        octagonal(u, 0, 2.5, 2.5, (up(9.4), up(18.4)), OCHRE, solid=True),
        octagonal(u, 0, 2.75, 2.75, (up(15.2), up(15.5)), WHITE),
        octagonal(u, 0, 2.75, 2.75, (up(18.4), up(18.8)), WHITE),
        octagonal(u, 0, 2.0, 2.0, (up(18.8), up(21.4)), OCHRE),
        octagonal(u, 0, 2.25, 2.25, (up(21.4), up(21.7)), WHITE),
        octagonal(u, 0, 2.15, 0.1, (up(21.7), up(24.0)), COVER),
    ]
    found += cross(u, 0, up(23.9), 1.4, METAL)
    for level, radius, width in ((15.8, 2.31, 0.8), (19.1, 1.85, 0.7)):
        found += front_opening(u + radius, 0, width, up(level), up(level + 1.3), up(level + 1.9), WHITE, DOOR)
        for side in (-1, 1):
            found += side_opening(side * radius, side, u, width, up(level), up(level + 1.3), up(level + 1.9),
                                  WHITE, DOOR)
    return found


def mother_church() -> dict:
    return {"name": "Igreja Matriz de São José", "anchor": ANCHOR, "heading": HEADING, "base_m": 0.0,
            "replaces": [OUTLINE_ID], "parts": churchyard() + nave() + facade() + tower()}


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera os prédios notáveis de São José do Egito.")
    parser.add_argument("--output", type=Path, required=True)
    folder = parser.parse_args().output / "regions/sao_jose_do_egito/remarkable_buildings"
    folder.mkdir(parents=True, exist_ok=True)
    buildings = [mother_church()]
    document = {"attribution": ATTRIBUTION, "buildings": buildings}
    target = folder / "buildings.json"
    target.write_text(json.dumps(document, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    print(f"{target}: {target.stat().st_size} bytes, {sum(len(b['parts']) for b in buildings)} partes")


if __name__ == "__main__":
    main()
