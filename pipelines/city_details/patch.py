# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2"]
# ///
import argparse
import json
import os
import shutil
import zlib
from collections import Counter, defaultdict
from pathlib import Path

from build import add_floor, land_cover, tile_of
from geometry import Projection
from halls import halls_of
from pavements import SCROLLED_WALK_STREETS, Carriageways, painted_kerbs, walk_floors
from quay_levels import share_quays
from regions import DATA, REGIONS, source_folder
from shapely.geometry import box
from street_furniture import CITY_BOUNDS
from street_index import read_streets

SECTIONS = ("floors", "quays", "roses", "bridges", "objects", "edges", "crossings", "wires", "halls")
SCROLLS = "portuguese_scrolls"
NEARBY_M = 120.0
KERB = "painted_kerb"
ILLUSTRATIVE = "calçada da Avenida Marquês de Olinda e frente, cobertura e letreiro do Centro de Artesanato"
CREDIT = (
    " Rosa dos Ventos medida em fotos de Portal da Copa/ME e Juniorpetjua (CC BY 3.0 br) e Junancy B Wanderley Jr"
    " (CC BY-SA 4.0); placa do Marco Zero a partir de fotos de Karlavidal (CC BY-SA 3.0). Centro de Artesanato e"
    " calçada da Marquês de Olinda a partir de fotos de Joelkaula e Leonaardog (CC BY-SA 4.0), Portal da Copa/ME e"
    " Wilfredo Rodríguez (CC0 e CC BY-SA 4.0). Letras: Pinyon Script, PT Serif e Poppins (SIL OFL 1.1)."
)


def read_tiles(folder: Path):
    tiles = defaultdict(lambda: {section: [] for section in SECTIONS})
    for path in folder.glob("*/*.bin"):
        content = json.loads(zlib.decompress(path.read_bytes()))
        tiles[(int(path.parent.name), int(path.stem))].update(content)
    for content in tiles.values():
        content["floors"] = [floor for floor in content["floors"] if floor["kind"] != SCROLLS]
        content["edges"] = [edge for edge in content["edges"] if edge["kind"] != KERB]
        content["halls"] = []
    return tiles


def main() -> None:
    parser = argparse.ArgumentParser(description="Acrescenta os lugares do Recife aos blocos já gerados.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--from", dest="source", type=Path, required=True, help="pasta city_details pronta")
    parser.add_argument("--to", dest="output", type=Path, required=True, help="pasta city_details nova")
    options = parser.parse_args()
    region, output = options.region, options.output
    bounds = REGIONS[region]
    projection = Projection(bounds)
    frame = box(*projection.metres(*bounds[:2]), *projection.metres(*bounds[2:]))
    streets_data = Path(os.environ.get("EARTH_STREETS") or DATA / "regions")
    streets = read_streets(streets_data / region / "streets" if (streets_data / region).exists()
                           else streets_data / "regions" / region / "streets", CITY_BOUNDS, projection)
    _, water = land_cover(source_folder(region) / "landcover.geojson", projection, frame)
    dry = frame.difference(water)
    scrolled = [street.line for street in streets if street.name in SCROLLED_WALK_STREETS]
    streets = [street for street in streets if any(street.line.distance(line) < NEARBY_M for line in scrolled)]
    tiles = read_tiles(options.source)
    counts, roads = Counter(), Carriageways(streets)
    for kind, order, area in walk_floors(streets, dry):
        if kind == SCROLLS:
            add_floor(tiles, counts, projection, kind, order, area, roads)
    for line in painted_kerbs(streets, dry):
        for first, second in zip(line.coords, line.coords[1:]):
            ends = [projection.degrees(first), projection.degrees(second)]
            tiles[tile_of(ends[0])]["edges"].append({"kind": KERB, "line": ends})
            counts[KERB] += 1
    for hall in halls_of(DATA / "regions" / region / "buildings", projection):
        tiles[tile_of(hall["corners"][0])]["halls"].append(hall)
        counts["hall"] += 1
    if not counts[SCROLLS]:
        raise SystemExit(f"nenhuma calçada desenhada: {sorted(SCROLLED_WALK_STREETS)} não está nas ruas lidas")
    shutil.rmtree(output, ignore_errors=True)
    share_quays(tiles)
    for (x, y), content in tiles.items():
        (output / str(x)).mkdir(parents=True, exist_ok=True)
        compressed = zlib.compress(json.dumps(content, ensure_ascii=False, separators=(",", ":")).encode(), 9)
        (output / str(x) / f"{y}.bin").write_bytes(compressed)
    shutil.copy(options.source / "heritage.json", output / "heritage.json")
    metadata = json.loads((options.source / "metadata.json").read_text(encoding="utf-8"))
    metadata["attribution"] = metadata["attribution"].replace(CREDIT, "") + CREDIT
    metadata["illustrative"] = [item for item in metadata["illustrative"] if item != ILLUSTRATIVE] + [ILLUSTRATIVE]
    (output / "metadata.json").write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"{region}: {len(tiles)} blocos, {dict(counts)}")


if __name__ == "__main__":
    main()
