# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2"]
# ///
import argparse
import json
import re
import shutil
from pathlib import Path

from marco_breakwater import bounds_of, refine_breakwater
from marco_clearance import clear_walkway
from halls import halls_of
from marco_common import Tiles, degrees, metres, osm_ways
from marco_park import refine_park
from marco_square import refine_square
from quay_levels import share_quays
from street_furniture import CITY_BOUNDS
from street_index import read_streets


class Frame:
    def metres(self, longitude: float, latitude: float) -> tuple[float, float]:
        return metres((longitude, latitude))

    def degrees(self, spot: tuple[float, float]) -> list:
        return degrees(spot)

CREDIT = (
    " Marco Zero, Parque das Esculturas e molhe: traçado do OpenStreetMap (ODbL); desenho a partir de fotos de"
    " Junancy B Wanderley Jr e LeonardoOG (CC BY 4.0 e CC BY-SA 4.0), adonis (CC BY-SA 2.5), Rodrigo Pereira da Silva"
    " (CC BY-SA 3.0), Leonaardog (CC BY-SA 3.0 e 4.0), Wilfredo Rodríguez (CC0) e Portal da Copa/ME (CC BY 3.0 br). Formas das pedras: Poly Haven (CC0)."
)
EARLIER_CREDIT = re.compile(r" Marco Zero, Parque das Esculturas e molhe:.*?Poly Haven \(CC0\)\.")
ILLUSTRATIVE = "faixa e azulejos da borda, mobiliário da praça, fachadas dos Armazéns do Porto, fileiras de esculturas e pedras do molhe"


def place_halls(tiles: Tiles, buildings: Path) -> None:
    for content in tiles.content.values():
        content["halls"] = []
    for hall in halls_of(buildings, Frame()):
        tiles.tile(hall["corners"][0])["halls"].append(hall)


def refine(folder: Path, osm: Path, palms: Path, streets: Path, buildings: Path) -> None:
    ways = osm_ways(osm)
    listed = json.loads(palms.read_text(encoding="utf-8"))["palms"]
    tiles = Tiles(folder)
    spots = [metres((palm["longitude"], palm["latitude"])) for palm in listed]
    refine_square(tiles, ways, spots, read_streets(streets, CITY_BOUNDS, Frame()))
    ground = refine_breakwater(tiles, ways)
    refine_park(tiles, ground)
    clear_walkway(tiles)
    place_halls(tiles, buildings)
    share_quays(tiles.content)
    tiles.write()
    path = folder / "metadata.json"
    metadata = json.loads(path.read_text(encoding="utf-8"))
    west, south, east, north = bounds_of(ground)
    low, high = degrees((west, south)), degrees((east, north))
    old = metadata["bounds"]
    metadata["bounds"] = [min(old[0], low[0]), min(old[1], low[1]), max(old[2], high[0]), max(old[3], high[1])]
    metadata["attribution"] = EARLIER_CREDIT.sub("", metadata["attribution"]) + CREDIT
    metadata["illustrative"] = [item for item in metadata["illustrative"] if "fileiras de esculturas" not in item] + [ILLUSTRATIVE]
    path.write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description="Detalha o Marco Zero, o Parque das Esculturas e o molhe.")
    parser.add_argument("--from", dest="source", type=Path, required=True, help="pasta city_details pronta")
    parser.add_argument("--to", dest="output", type=Path, required=True, help="pasta city_details nova")
    parser.add_argument("--osm", type=Path, required=True, help="resposta do Overpass; baixada se não existir")
    parser.add_argument("--palms", type=Path, required=True, help="palms.json da vegetação")
    parser.add_argument("--streets", type=Path, required=True, help="pasta streets da região")
    parser.add_argument("--buildings", type=Path, required=True, help="pasta buildings da região")
    options = parser.parse_args()
    if options.source.resolve() == options.output.resolve():
        raise SystemExit("--from e --to precisam ser pastas diferentes")
    shutil.rmtree(options.output, ignore_errors=True)
    shutil.copytree(options.source, options.output)
    refine(options.output, options.osm, options.palms, options.streets, options.buildings)


if __name__ == "__main__":
    main()
