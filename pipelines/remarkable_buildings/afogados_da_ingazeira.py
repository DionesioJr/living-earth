# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import json
from pathlib import Path

from church_shapes import GLASS, cross, drum, front_opening, gable, pediment, side_opening
from parts import box

ATTRIBUTION = (
    "Catedral do Senhor Bom Jesus dos Remédios (Afogados da Ingazeira): forma e cores estimadas a partir das fotos "
    "de Pádua.gbr (CC0, 2024), Moraisalim (CC BY-SA 4.0, 2020) e Carlos Eduardo Neves (CC BY-SA 3.0), "
    "Wikimedia Commons; alturas estimadas; contorno Overture Maps"
)
OUTLINE_ID = "2485089e-8f4e-4377-8ed3-f67e9cdec759"
ANCHOR = [-37.638129, -7.750058]
HEADING = 243.4

OLIVE, WHITE, DOOR, SHUTTER = "#6d6b3c", "#e9e7df", "#3b2a22", "#8a4a38"
ROOF, STONE, SPIRE, CONE = "#a4563a", "#b7a78f", "#c8c8c0", "#84813a"
BASE = 1.2


def up(z: float) -> float:
    return round(BASE + z, 2)


def steps() -> list:
    found = [box((-23.7, 22.5), (-8, 8), (0, BASE), STONE, solid=True)]
    for index in range(6):
        height = BASE - index * 0.2
        found.append(box((22.5 + index * 0.55, 23.05 + index * 0.55), (-7, 7), (0, height), STONE, reach="middle"))
    return found


def nave() -> list:
    found = [
        box((-23.7, 20), (-7.6, 7.6), (up(0), up(8.6)), OLIVE, solid=True),
        box((-23.8, 20), (-7.75, 7.75), (up(8.6), up(9.0)), WHITE),
        gable((-23.9, 19.8), (-8.0, 8.0), up(9.0), up(13.2), ROOF),
        box((-23.75, -23.6), (-7.6, 7.6), (up(0), up(8.6)), OLIVE),
    ]
    for side in (-1, 1):
        for index in range(7):
            u = -19.5 + index * 5.6
            found += side_opening(side * 7.6, side, u, 1.5, up(2.6), up(5.6), up(7.0), WHITE, GLASS, "glass")
            found.append(box((u + 2.55, u + 3.05), tuple(sorted((side * 7.6, side * 7.95))), (up(0), up(9.4)), WHITE))
            found.append(drum(u + 2.8, side * 7.75, (0.28, 0.02), (up(9.4), up(10.8)), WHITE, 4, reach="middle"))
    return found


def facade() -> list:
    found = [
        box((20, 20.5), (-8, 8), (up(0), up(8.4)), OLIVE, solid=True),
        box((20.05, 20.65), (-8.1, 8.1), (up(8.4), up(8.75)), WHITE),
        pediment((19.9, 20.45), (-5.2, 5.2), up(8.75), up(16.0), WHITE),
        pediment((20.3, 20.52), (-4.6, 4.6), up(8.8), up(15.2), OLIVE),
        box((20, 22.3), (-3.2, 3.2), (up(0), up(7.2)), OLIVE, solid=True),
        box((20, 22.5), (-3.4, 3.4), (up(7.2), up(7.55)), WHITE),
        pediment((22.1, 22.45), (-3.0, 3.0), up(5.6), up(9.4), WHITE),
        pediment((22.3, 22.5), (-2.4, 2.4), up(5.7), up(8.7), OLIVE),
        box((22.35, 22.5), (-8.05, 8.05), (up(9.45), up(9.6)), WHITE, reach="middle"),
    ]
    found += front_opening(22.5, 0, 3.0, up(0), up(4.2), up(6.4), WHITE, DOOR)
    for v in (-5.6, 5.6):
        found += front_opening(20.5, v, 1.8, up(0), up(3.4), up(4.9), WHITE, DOOR)
        found.append(box((20.5, 20.62), (v - 2.2, v + 2.2), (up(6.6), up(6.85)), WHITE, reach="middle"))
    found += front_opening(20.52, 0, 2.6, up(9.6), up(12.2), up(13.8), WHITE, GLASS, "glass")
    for index in range(33):
        v = -8.0 + index * 0.5
        found.append(box((22.38, 22.47), (v - 0.06, v + 0.06), (up(8.75), up(9.45)), WHITE, reach="near"))
    found.append(box((20.5, 22.5), (-8.05, -7.9), (up(8.4), up(8.75)), WHITE))
    found.append(box((20.5, 22.5), (7.9, 8.05), (up(8.4), up(8.75)), WHITE))
    for v in (-7.75, 7.75):
        found.append(box((20.2, 20.9), (v - 0.4, v + 0.4), (up(0), up(11.0)), WHITE))
        found.append(drum(20.55, v, (0.45, 0.02), (up(11.0), up(14.0)), WHITE, 4))
        found += cross(20.55, v, up(13.9), 0.9, SPIRE)
    return found


def tower() -> list:
    u, half = (15.6, 19.8), 2.15
    found = [box(u, (-half, half), (up(8.6), up(22.0)), OLIVE, solid=True)]
    for v in (-half, half):
        for edge in u:
            found.append(box((edge - 0.18, edge + 0.18), (v - 0.18, v + 0.18), (up(9), up(22.0)), WHITE))
            found.append(drum(edge, v, (0.3, 0.02), (up(22.3), up(24.8)), WHITE, 4))
    for level in (15.4, 18.6, 22.0):
        found.append(box((u[0] - 0.25, u[1] + 0.25), (-half - 0.25, half + 0.25), (up(level), up(level + 0.3)), WHITE))
    for v in (-0.8, 0.8):
        found += front_opening(u[1], v, 0.95, up(16.0), up(17.3), up(18.2), WHITE, SHUTTER)
        for side in (-1, 1):
            found += side_opening(side * half, side, 17.7 + v, 0.95, up(16.0), up(17.3), up(18.2), WHITE, SHUTTER)
    found.append(box((u[1], u[1] + 0.08), (-0.95, 0.95), (up(19.4), up(21.3)), WHITE, reach="middle"))
    found.append(box((u[1] + 0.08, u[1] + 0.1), (-0.05, 0.05), (up(20.3), up(21.1)), DOOR, reach="near"))
    found.append(box((u[1] + 0.08, u[1] + 0.1), (-0.05, 0.6), (up(20.3), up(20.4)), DOOR, reach="near"))
    found.append(pediment((u[1] - 0.2, u[1] + 0.1), (-1.6, 1.6), up(22.3), up(24.2), WHITE))
    found.append(drum(17.7, 0, (1.9, 0.12), (up(22.3), up(29.6)), SPIRE))
    found += cross(17.7, 0, up(29.5), 1.6, SPIRE)
    return found


def turret() -> list:
    u, v = 18.3, -5.3
    found = [
        drum(u, v, (1.75, 1.75), (up(8.6), up(15.0)), OLIVE, 16, solid=True),
        drum(u, v, (1.95, 1.95), (up(14.4), up(15.0)), WHITE, 16),
        drum(u, v, (1.85, 1.85), (up(12.0), up(12.2)), WHITE, 16),
        drum(u, v, (2.1, 0.08), (up(15.0), up(20.4)), CONE, 16),
    ]
    found += cross(u, v, up(20.3), 1.0, SPIRE)
    found += front_opening(u + 1.74, v, 0.5, up(10.0), up(11.0), up(11.5), WHITE, GLASS, "glass")
    return found


def cathedral() -> dict:
    return {"name": "Catedral do Senhor Bom Jesus dos Remédios", "anchor": ANCHOR, "heading": HEADING,
            "base_m": 0.0, "replaces": [OUTLINE_ID],
            "parts": steps() + nave() + facade() + tower() + turret()}


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera os prédios notáveis de Afogados da Ingazeira.")
    parser.add_argument("--output", type=Path, required=True)
    folder = parser.parse_args().output / "regions/afogados_da_ingazeira/remarkable_buildings"
    folder.mkdir(parents=True, exist_ok=True)
    buildings = [cathedral()]
    document = {"attribution": ATTRIBUTION, "buildings": buildings}
    target = folder / "buildings.json"
    target.write_text(json.dumps(document, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    print(f"{target}: {target.stat().st_size} bytes, {sum(len(b['parts']) for b in buildings)} partes")


if __name__ == "__main__":
    main()
