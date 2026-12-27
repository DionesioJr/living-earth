# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "scipy>=1.14"]
# ///
import argparse
import json
import shutil
import subprocess
import sys
from pathlib import Path

from regions import REGIONS_DIR, output_path

ROAD_BED_M = 0.25


def main() -> None:
    parser = argparse.ArgumentParser(description="Calcula o perfil das ruas de uma região e publica no lugar.")
    parser.add_argument("region")
    parser.add_argument("work", type=Path)
    options = parser.parse_args()
    streets = output_path(options.region)
    if "profile" in json.loads((streets / "metadata.json").read_text(encoding="utf-8")):
        print(f"{options.region}: ruas já têm perfil.")
        return
    region = REGIONS_DIR / options.region
    result, bands = options.work / "profile", options.work / "bands"
    shutil.rmtree(result, ignore_errors=True)
    shutil.rmtree(bands, ignore_errors=True)
    command = [sys.executable, str(Path(__file__).with_name("profile_parts.py")), "--streets", str(streets),
               "--terrain", str(region / "terrain"), "--water", str(region / "water"), "--output", str(result),
               "--work", str(bands), "--bed", str(ROAD_BED_M)]
    subprocess.run(command, check=True)
    for extra in ("coverage.json",):
        if (streets / extra).exists():
            shutil.copy(streets / extra, result / extra)
    shutil.rmtree(streets)
    shutil.move(result, streets)
    shutil.rmtree(bands, ignore_errors=True)


if __name__ == "__main__":
    main()
