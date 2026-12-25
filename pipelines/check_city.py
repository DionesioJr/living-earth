# /// script
# requires-python = ">=3.11"
# ///
import argparse
import json
import sys
import tomllib
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REGIONS = ROOT / "data/regions"
STANDARD = ROOT / "pipelines/city_standard.toml"
NOT_CITIES = {"everest", "aconcagua"}


def known_height_share(folder: Path) -> float:
    known = total = 0
    for path in folder.glob("*/*.bin"):
        buildings = json.loads(zlib.decompress(path.read_bytes()))["buildings"]
        total += len(buildings)
        known += sum(building["height"] is not None for building in buildings)
    return known / max(total, 1)


def problems(subject: dict, folder: Path) -> list[str]:
    path = folder / "metadata.json"
    if not path.exists():
        return ["falta gerar"]
    metadata = json.loads(path.read_text(encoding="utf-8"))
    found = [f"sem {key} no metadata" for key in subject.get("metadata_has", []) if key not in metadata]
    found += [
        f"{key} diferente de {value}"
        for key, value in subject.get("metadata_equals", {}).items()
        if metadata.get(key) != value
    ]
    found += [
        f"{key} sem {word}"
        for key, words in subject.get("metadata_mentions", {}).items()
        for word in words
        if word not in str(metadata.get(key, ""))
    ]
    if least := subject.get("least_known_height"):
        share = known_height_share(folder)
        if share < least:
            found.append(f"{share:.0%} dos prédios com altura, mínimo {least:.0%}")
    return found


def check(city: str, standard: dict) -> int:
    print(f"\n{city}")
    missing = 0
    for subject in standard["subject"]:
        if subject["applies_to"] == "coastal cities" and city in standard["inland_capitals"]:
            continue
        found = problems(subject, REGIONS / city / subject["folder"])
        missing += bool(found)
        print(f"  {'FALTA' if found else 'ok':<6}{subject['name']}{': ' + '; '.join(found) if found else ''}")
    return missing


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="Compara cidades com o padrão de qualidade.")
    parser.add_argument("cities", nargs="*", help="nome da pasta da cidade; vazio confere todas")
    cities = parser.parse_args().cities or sorted(
        path.name for path in REGIONS.iterdir() if path.is_dir() and path.name not in NOT_CITIES
    )
    standard = tomllib.loads(STANDARD.read_text(encoding="utf-8"))
    missing = {city: check(city, standard) for city in cities}
    print("\nResumo:", ", ".join(f"{city} {count or 'completa'}" for city, count in missing.items()))
    raise SystemExit(any(missing.values()))


if __name__ == "__main__":
    main()
