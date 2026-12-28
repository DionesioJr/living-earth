# /// script
# requires-python = ">=3.11"
# ///
import argparse
import json
import os
from pathlib import Path

import buildings_of_note_aracaju as aracaju
import buildings_of_note_aurora as aurora
import buildings_of_note_bonito as bonito
import buildings_of_note_jaboatao as jaboatao
import buildings_of_note_joao_pessoa as joao_pessoa
import buildings_of_note_nova_cruz as nova_cruz
import buildings_of_note_recife as recife
import buildings_of_note_rio_de_janeiro as rio_de_janeiro

DATA = Path(os.environ.get("EARTH_BUILDINGS_OF_NOTE") or Path(__file__).resolve().parents[2] / "data")
REGIONS = {"recife": (recife, aurora, jaboatao, nova_cruz), "bonito": (bonito,), "joao_pessoa": (joao_pessoa,), "aracaju": (aracaju,), "rio_de_janeiro": (rio_de_janeiro,)}


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera a tabela dos prédios descritos um a um.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    attribution = ". ".join(part.ATTRIBUTION for part in REGIONS[region])
    photos, found_styles, found_buildings = [], {}, {}
    for part in REGIONS[region]:
        photos += part.PHOTOS
        found_styles |= part.styles()
        found_buildings |= part.buildings()
    used = {entry["style"] for entry in found_buildings.values() if "style" in entry}
    used |= {part["style"] for entry in found_buildings.values()
             for part in (*entry.get("fronts", []), *entry.get("towers", []))}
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
