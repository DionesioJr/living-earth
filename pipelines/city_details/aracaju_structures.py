# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import json
import math
import os
import zlib
from pathlib import Path

from buildings_of_note_aracaju import (
    ARCH_BLUE,
    CATHEDRAL,
    CATHEDRAL_TOWERS,
    HILL_CHURCH,
    HILL_TOWER,
    PIER_WHITE,
    SLATE,
    SPIRE_WHITE,
)

DATA = Path(os.environ.get("EARTH_DATA") or Path(__file__).resolve().parents[2] / "data")
REGION = "aracaju"
LEVEL_DEGREES = 180 / 2**14
METRES = 111_195
MARK = "aju:"
ARCHES_AT = (-37.0482133, -10.9888804)
ARCH_FACING = float(os.environ.get("ARACAJU_ARCH_FACING", "305"))
ARCH_PILLAR_M = 1.0
ARCH_OPENING_M = 2.4
ARCH_DEPTH_M = 1.0
ARCH_HEIGHTS_M = (11.0, 14.5, 14.5, 11.0)
ARCH_SLICES = 8
PIER_PILLARS = ((-37.047655, -10.913236), (-37.047655, -10.913298))
PIER_SHELTER = (-37.047405, -10.913262)


def shifted(origin: tuple[float, float], east: float, north: float) -> list[float]:
    longitude, latitude = origin
    scale = METRES * math.cos(math.radians(latitude))
    return [round(longitude + east / scale, 7), round(latitude + north / METRES, 7)]


def axes(bearing: float) -> tuple[tuple[float, float], tuple[float, float]]:
    angle = math.radians(bearing)
    out = (math.sin(angle), math.cos(angle))
    return out, (-out[1], out[0])


def block(origin, bearing: float, across: tuple[float, float], depth: tuple[float, float]) -> list:
    out, along = axes(bearing)
    corners = [(across[0], depth[0]), (across[1], depth[0]), (across[1], depth[1]), (across[0], depth[1])]
    ring = [shifted(origin, along[0] * a + out[0] * d, along[1] * a + out[1] * d) for a, d in corners]
    twice = sum(p[0] * q[1] - q[0] * p[1] for p, q in zip(ring, ring[1:] + ring[:1]))
    if twice < 0:
        ring.reverse()
    return ring + ring[:1]


def piece(name: str, ring: list, style: str, low: float, high: float, color: str) -> tuple[dict, dict]:
    building = {"id": MARK + name, "name": None, "kind": None, "height": round(high, 2),
                "height_source": "described_structure", "floors": None, "min_height": None, "rings": [ring]}
    note = {"style": style, "height_m": round(high, 2), "roof": color}
    if low > 0:
        note["from_m"] = round(low, 2)
    return building, note


def spires(label: str, ring: list, plan: dict, style: str, color: str) -> list:
    origin = tuple(ring[0])
    scale = METRES * math.cos(math.radians(origin[1]))
    out, along = axes(plan["toward"])
    points = [((lon - origin[0]) * scale, (lat - origin[1]) * METRES) for lon, lat in ring]
    across = [x * along[0] + y * along[1] for x, y in points]
    ahead = max(x * out[0] + y * out[1] for x, y in points)
    middle = (min(across) + max(across)) / 2
    half, steps = plan["width"] / 2, 14
    found = []
    for tower, offset in enumerate(plan["offsets"]):
        centre, front = middle + offset, ahead + 0.45 - half
        for step in range(steps):
            size = (half - 0.35) * (1 - step / steps) + 0.12
            low = plan["height"] + plan["spire"] * step / steps
            found.append(piece(f"{label}{tower}_{step}",
                               block(origin, plan["toward"], (centre - size, centre + size),
                                     (front - size, front + size)),
                               style, low, low + plan["spire"] / steps, color))
        cross = plan["height"] + plan["spire"]
        for name, width, low, high in (("post", 0.09, cross, cross + 1.8), ("arm", 0.55, cross + 1.1, cross + 1.3)):
            found.append(piece(f"{label}{tower}_{name}",
                               block(origin, plan["toward"], (centre - width, centre + width),
                                     (front - 0.09, front + 0.09)),
                               style, low, high, color))
    return found


def arches() -> list:
    found = []
    outer = ARCH_OPENING_M / 2 + ARCH_PILLAR_M
    pitch = ARCH_OPENING_M + ARCH_PILLAR_M
    first = -pitch * (len(ARCH_HEIGHTS_M) - 1) / 2
    springs = [height - outer for height in ARCH_HEIGHTS_M]
    depth = (-ARCH_DEPTH_M / 2, ARCH_DEPTH_M / 2)
    for post in range(len(ARCH_HEIGHTS_M) + 1):
        centre = first - pitch / 2 + post * pitch
        top = max(springs[max(post - 1, 0) : post + 1])
        found.append(piece(f"arch_post{post}",
                           block(ARCHES_AT, ARCH_FACING,
                                 (centre - ARCH_PILLAR_M / 2, centre + ARCH_PILLAR_M / 2), depth),
                           "aju_arch", 0.0, top, ARCH_BLUE))
    inner = ARCH_OPENING_M / 2
    for arch, spring in enumerate(springs):
        centre = first + arch * pitch
        step = 2 * outer / ARCH_SLICES
        for slot in range(ARCH_SLICES):
            left = -outer + slot * step
            middle = left + step / 2
            high = spring + math.sqrt(max(outer**2 - middle**2, 0.0))
            low = spring + math.sqrt(max(inner**2 - middle**2, 0.0))
            found.append(piece(f"arch{arch}_{slot}",
                               block(ARCHES_AT, ARCH_FACING, (centre + left, centre + left + step), depth),
                               "aju_arch", low, max(high, low + 0.5), ARCH_BLUE))
    return found


def pier() -> list:
    found = []
    for number, at in enumerate(PIER_PILLARS):
        for name, half, low, high in (("base", 1.1, 0.0, 1.4), ("shaft", 0.7, 1.4, 7.4),
                                      ("cap", 0.95, 7.4, 8.0), ("figure", 0.28, 8.0, 9.6)):
            found.append(piece(f"pier{number}_{name}", block(at, 90, (-half, half), (-half, half)),
                               "aju_pier", low, high, PIER_WHITE))
    found.append(piece("shelter_roof", block(PIER_SHELTER, 90, (-8.0, 8.0), (-4.5, 4.5)),
                       "aju_pier", 3.6, 4.0, PIER_WHITE))
    for number, (across, ahead) in enumerate(((-5.0, -2.5), (5.0, -2.5), (-5.0, 2.5), (5.0, 2.5))):
        found.append(piece(f"shelter_post{number}",
                           block(PIER_SHELTER, 90, (across - 0.15, across + 0.15), (ahead - 0.15, ahead + 0.15)),
                           "aju_pier", 0.0, 3.6, PIER_WHITE))
    return found


def tile_of(point: list) -> tuple[int, int]:
    return int((point[0] + 180) // LEVEL_DEGREES), int((90 - point[1]) // LEVEL_DEGREES)


def tile_path(folder: Path, tile: tuple[int, int]) -> Path:
    return folder / str(tile[0]) / f"{tile[1]}.bin"


def read(path: Path) -> list:
    return json.loads(zlib.decompress(path.read_bytes()))["buildings"] if path.exists() else []


def footprint(folder: Path, identifier: str) -> list:
    for path in folder.glob("*/*.bin"):
        for building in read(path):
            if building["id"] == identifier:
                return building["rings"][0]
    raise SystemExit(f"contorno não encontrado: {identifier}")


def main() -> None:
    argparse.ArgumentParser(description="Acrescenta torres, arcos e a Ponte do Imperador de Aracaju.").parse_args()
    folder = DATA / "regions" / REGION / "buildings"
    found = spires("cathedral", footprint(folder, CATHEDRAL), CATHEDRAL_TOWERS, "aju_slate", SLATE)
    found += spires("hill", footprint(folder, HILL_CHURCH), HILL_TOWER, "aju_spire_white", SPIRE_WHITE)
    found += arches() + pier()
    tiles: dict = {}
    for building, _ in found:
        tiles.setdefault(tile_of(building["rings"][0][0]), []).append(building)
    for tile, added in tiles.items():
        path = tile_path(folder, tile)
        kept = [item for item in read(path) if not str(item["id"]).startswith(MARK)]
        path.parent.mkdir(parents=True, exist_ok=True)
        content = json.dumps({"buildings": kept + added}, ensure_ascii=False, separators=(",", ":")).encode()
        path.write_bytes(zlib.compress(content, 9))
    metadata_path = folder / "metadata.json"
    metadata = json.loads(metadata_path.read_text(encoding="utf-8"))
    total = sum(len(read(path)) for path in folder.glob("*/*.bin"))
    metadata["count"] = total
    metadata["described_structures"] = {
        "count": len(found),
        "note": "torres, arcos e Ponte do Imperador montados em peças; medidas estimadas por fotos",
    }
    metadata_path.write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    notes_path = DATA / "regions" / REGION / "buildings_of_note/notes.json"
    notes = json.loads(notes_path.read_text(encoding="utf-8"))
    notes["buildings"] |= {building["id"]: note for building, note in found}
    used = {note["style"] for _, note in found}
    from buildings_of_note_aracaju import styles

    notes["styles"] |= {name: value for name, value in styles().items() if name in used}
    notes_path.write_text(json.dumps(notes, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"{REGION}: {len(found)} peças em {len(tiles)} blocos")


if __name__ == "__main__":
    main()
