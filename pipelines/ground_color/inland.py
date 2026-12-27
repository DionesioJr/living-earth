# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy>=2", "pillow>=11", "pyproj>=3.7", "rasterio>=1.4", "scipy>=1.14", "shapely>=2.1"]
# ///
import argparse
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1]))

from city_registry import DATA, REFERENCE

DETAIL = "regions/{}/ground_color/detail.png"


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera a cor do chão de uma cidade do interior.")
    parser.add_argument("region")
    parser.add_argument("work", type=Path)
    options = parser.parse_args()
    here = Path(__file__).parent
    colors = options.work / "colors"
    subprocess.run([sys.executable, str(here.parent / "building_colors/reference.py"), "--region", options.region,
                    "--cache", str(colors)], check=True)
    composed = Path(tempfile.gettempdir()) / "earth-ground" / options.region
    (composed / options.region).mkdir(parents=True, exist_ok=True)
    for name in (colors / options.region).iterdir():
        if name.name.startswith(("reference", "calibration_")):
            shutil.copy(name, composed / options.region / name.name)
    subprocess.run([sys.executable, str(here / "build.py"), "--region", options.region, "--data", str(DATA),
                    "--work", str(composed), "--output", str(DATA / "regions")], check=True)
    shutil.copy(REFERENCE / DETAIL.format("recife"), DATA / DETAIL.format(options.region))
    shutil.rmtree(composed, ignore_errors=True)


if __name__ == "__main__":
    main()
