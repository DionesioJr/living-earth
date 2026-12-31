# /// script
# requires-python = ">=3.11"
# ///
import argparse
import json
import sys
import tomllib
import zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REGIONS = ROOT / "data/regions"
STANDARD = ROOT / "pipelines/city_standard.toml"
NOT_CITIES = {"everest", "aconcagua"}
INLAND = json.loads((ROOT / "pipelines/capitals.json").read_text(encoding="utf-8"))


def height_shares(folder: Path) -> tuple[float, float]:
    measured = estimated = total = 0
    for path in folder.glob("*/*.bin"):
        buildings = json.loads(zlib.decompress(path.read_bytes()))["buildings"]
        total += len(buildings)
        measured += sum(building["height"] is not None for building in buildings)
        estimated += sum("estimated_height" in building for building in buildings)
    total = max(total, 1)
    return measured / total, estimated / total


def problems(subject: dict, folder: Path, ignored: list[str]) -> list[str]:
    path = folder / "metadata.json"
    if not path.exists():
        return ["falta gerar"]
    metadata = json.loads(path.read_text(encoding="utf-8"))
    found = [f"sem {key} no metadata" for key in subject.get("metadata_has", []) if key not in metadata]
    found += [
        f"{key} diferente de {value}"
        for key, value in subject.get("metadata_equals", {}).items()
        if key not in ignored and metadata.get(key) != value
    ]
    found += [
        f"{key} sem {word}"
        for key, words in subject.get("metadata_mentions", {}).items()
        for word in words
        if word not in str(metadata.get(key, ""))
    ]
    if least := subject.get("least_known_height"):
        measured, estimated = height_shares(folder)
        if measured < least:
            found.append(
                f"{measured:.0%} dos prédios com altura medida (mais {estimated:.0%} só estimada), mínimo {least:.0%}"
            )
    if subject["folder"] == "lots" and (loose := unlinked_lots(folder)):
        found.append(f"{loose} blocos com muros ligados a prédios que mudaram: gerar os lotes de novo")
    return found


def unlinked_lots(folder: Path) -> int:
    def is_loose(path: Path) -> bool:
        lots = json.loads(zlib.decompress(path.read_bytes()))
        buildings = folder.parent / "buildings" / path.relative_to(folder)
        known = json.loads(zlib.decompress(buildings.read_bytes()))["buildings"] if buildings.exists() else []
        return lots["buildings"] != len(known)

    with ThreadPoolExecutor(12) as pool:
        return sum(pool.map(is_loose, folder.glob("*/*.bin")))


def check(city: str, standard: dict) -> int:
    print(f"\n{city}")
    missing = 0
    inland = city in standard["inland_capitals"] or INLAND.get(city, {}).get("inland", False)
    ignored = standard["coastal_metadata"] if inland else []
    for subject in standard["subject"]:
        if subject["applies_to"] == "coastal cities" and inland:
            continue
        found = problems(subject, REGIONS / city / subject["folder"], ignored)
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
