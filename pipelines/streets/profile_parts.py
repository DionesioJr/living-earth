# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "scipy>=1.14"]
# ///
import argparse
import json
import math
import os
import shutil
import subprocess
import sys
from collections import Counter
from pathlib import Path

ROWS_PER_TERRAIN_TILE = 4
MARGIN_ROWS = 4


def tile_rows(streets: Path) -> Counter:
    weight: Counter = Counter()
    for path in streets.glob("*/*.bin"):
        weight[int(path.stem) // ROWS_PER_TERRAIN_TILE] += path.stat().st_size
    return weight


def split_rows(weight: Counter, parts: int) -> list[tuple[int, int]]:
    total, walked, bounds, first = sum(weight.values()), 0, [], min(weight)
    for row in range(min(weight), max(weight) + 1):
        walked += weight[row]
        if walked >= total * (len(bounds) + 1) / parts and len(bounds) < parts - 1:
            bounds.append((first, row))
            first = row + 1
    bounds.append((first, max(weight)))
    return [(low, high) for low, high in bounds if low <= high]


def link_streets(source: Path, target: Path, low: int, high: int) -> None:
    for path in source.glob("*/*.bin"):
        if low <= int(path.stem) <= high:
            (target / path.parent.name).mkdir(parents=True, exist_ok=True)
            os.symlink(path.resolve(), target / path.parent.name / path.name)
    shutil.copy(source / "metadata.json", target / "metadata.json")


def keep_core(part: Path, output: Path, low: int, high: int) -> int:
    kept = 0
    for folder, per_tile in ((".", ROWS_PER_TERRAIN_TILE), ("grading/12", 1)):
        for path in (part / folder).glob("[0-9]*/*.bin"):
            if low <= int(path.stem) // per_tile <= high:
                target = output / folder / path.parent.name
                target.mkdir(parents=True, exist_ok=True)
                shutil.move(path, target / path.name)
                kept += 1
    return kept


def main() -> None:
    parser = argparse.ArgumentParser(description="Calcula o perfil suave em faixas independentes, para caber na memória.")
    parser.add_argument("--streets", type=Path, required=True)
    parser.add_argument("--terrain", type=Path, required=True)
    parser.add_argument("--water", type=Path, required=True)
    parser.add_argument("--details", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--work", type=Path, required=True, help="pasta temporária, apagada ao fim de cada faixa")
    parser.add_argument("--parts", type=int, default=4)
    parser.add_argument("--bed", type=float, default=0.0)
    parser.add_argument("--only", type=int, nargs="*", help="faixas a calcular (padrão: todas)")
    options = parser.parse_args()
    bands = split_rows(tile_rows(options.streets), options.parts)
    options.output.mkdir(parents=True, exist_ok=True)
    largest = 0
    for number, (low, high) in enumerate(bands):
        if options.only is not None and number not in options.only:
            continue
        source, result = options.work / f"streets_{number}", options.work / f"profile_{number}"
        shutil.rmtree(source, ignore_errors=True)
        shutil.rmtree(result, ignore_errors=True)
        source.mkdir(parents=True)
        link_streets(options.streets, source, low * ROWS_PER_TERRAIN_TILE - MARGIN_ROWS,
                     (high + 1) * ROWS_PER_TERRAIN_TILE - 1 + MARGIN_ROWS)
        command = [sys.executable, str(Path(__file__).with_name("profile.py")), "--streets", str(source),
                   "--terrain", str(options.terrain), "--water", str(options.water), "--output", str(result),
                   "--bed", str(options.bed)]
        if options.details:
            command += ["--details", str(options.details)]
        print(f"faixa {number + 1} de {len(bands)}: linhas {low} a {high}", flush=True)
        subprocess.run(command, check=True)
        kept = keep_core(result, options.output, low, high)
        if kept > largest:
            largest = kept
            metadata = json.loads((result / "metadata.json").read_text(encoding="utf-8"))
            metadata["profile"]["computed_in_bands"] = len(bands)
            (options.output / "metadata.json").write_text(
                json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        shutil.copy(result / "grading" / "metadata.json", options.output / "grading" / "metadata.json")
        shutil.rmtree(source)
        shutil.rmtree(result)


if __name__ == "__main__":
    main()
