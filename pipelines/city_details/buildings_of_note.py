# /// script
# requires-python = ">=3.11"
# ///
import argparse
import json
import os
from pathlib import Path

from buildings_of_note_recife import ATTRIBUTION, PHOTOS, buildings, styles

DATA = Path(os.environ.get("EARTH_BUILDINGS_OF_NOTE") or Path(__file__).resolve().parents[2] / "data")
REGIONS = {"recife": (ATTRIBUTION, PHOTOS, styles, buildings)}


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera a tabela dos prédios descritos um a um.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    attribution, photos, region_styles, region_buildings = REGIONS[region]
    found_styles, found_buildings = region_styles(), region_buildings()
    used = {entry["style"] for entry in found_buildings.values() if "style" in entry}
    used |= {front["style"] for entry in found_buildings.values() for front in entry.get("fronts", [])}
    if missing := used - found_styles.keys():
        raise SystemExit(f"estilos sem descrição: {sorted(missing)}")
    notes = {
        "attribution": attribution,
        "photos": photos,
        "styles": {name: style for name, style in found_styles.items() if name in used},
        "buildings": found_buildings,
    }
    output = DATA / "regions" / region / "buildings_of_note"
    output.mkdir(parents=True, exist_ok=True)
    (output / "notes.json").write_text(json.dumps(notes, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"{region}: {len(found_buildings)} prédios, {len(notes['styles'])} estilos, {len(photos)} fotos")


if __name__ == "__main__":
    main()
