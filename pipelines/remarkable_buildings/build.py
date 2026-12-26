# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import json
from pathlib import Path

import novotel
from parts import to_local

ATTRIBUTION = (
    "Prédios notáveis: formas descritas à mão (Novotel Recife Marina, arquiteto Jerônimo Cunha Lima), "
    "contorno Overture Maps, píeres © colaboradores do OpenStreetMap (ODbL)"
)
REGIONS = ("recife",)


def pier_lines(source: Path) -> list:
    document = json.loads(source.read_text(encoding="utf-8"))
    return [
        [to_local(novotel.ANCHOR, novotel.HEADING_DEG, (point["lon"], point["lat"])) for point in way["geometry"]]
        for way in document["elements"]
    ]


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera a descrição dos prédios notáveis de uma região.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--data", type=Path, default=Path("data"))
    parser.add_argument("--output", type=Path)
    arguments = parser.parse_args()
    source = arguments.data / "source" / "remarkable_buildings" / arguments.region / "novotel_piers.json"
    output = arguments.output or arguments.data
    folder = output / "regions" / arguments.region / "remarkable_buildings"
    folder.mkdir(parents=True, exist_ok=True)
    document = {"attribution": ATTRIBUTION, "buildings": [novotel.building(pier_lines(source))]}
    target = folder / "buildings.json"
    target.write_text(json.dumps(document, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    print(f"{target}: {target.stat().st_size} bytes, {len(document['buildings'][0]['parts'])} partes")


if __name__ == "__main__":
    main()
