# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy>=2", "pillow>=11", "affine>=2.4"]
# ///
import argparse
import json
import sys
import zlib
from pathlib import Path

import numpy
from PIL import Image

from grid import CLASS_PIXELS, FAR_LEVEL, FINE_LEVEL, REGIONS, TILE_PIXELS, Area
from scenes import CBERS_SCENES

LARGEST_DATA_MB = 150
CLASSES = 5


def problems(folder: Path, region: str):
    metadata = json.loads((folder / "metadata.json").read_text())
    required = ("attribution", "license", "image_dates") if CBERS_SCENES[region] else ("attribution", "license")
    for name in required:
        if not metadata.get(name):
            yield f"metadata.json sem {name}"
    fine, far = Area(region, "fine"), Area(region, "far")
    first_x, first_y, last_x, last_y = fine.tiles
    expected = {
        FINE_LEVEL: fine.tiles,
        FINE_LEVEL - 1: (first_x // 2, first_y // 2, last_x // 2, last_y // 2),
        FAR_LEVEL: far.tiles,
    }
    for level, (left, top, right, bottom) in expected.items():
        for x in range(left, right):
            for y in range(top, bottom):
                path = folder / str(level) / str(x) / f"{y}.jpg"
                if not path.exists():
                    yield f"falta {path.relative_to(folder)}"
                elif Image.open(path).size != (TILE_PIXELS, TILE_PIXELS):
                    yield f"tamanho errado em {path.relative_to(folder)}"
                if level != FINE_LEVEL:
                    continue
                content = zlib.decompress(path.with_suffix(".class").read_bytes())
                if len(content) != CLASS_PIXELS**2 or numpy.frombuffer(content, numpy.uint8).max() >= CLASSES:
                    yield f"classes erradas em {path.with_suffix('.class').relative_to(folder)}"
    if not (folder / "detail.png").exists():
        yield "falta detail.png"
    size = sum(path.stat().st_size for path in folder.rglob("*") if path.is_file()) / 1e6
    print(f"{region}: {size:.1f} MB")
    if size > LARGEST_DATA_MB:
        yield f"dados acima de {LARGEST_DATA_MB} MB"


def main() -> None:
    parser = argparse.ArgumentParser(description="Confere a cor do chão gravada.")
    parser.add_argument("--region", default="recife", choices=REGIONS)
    parser.add_argument("--regions", type=Path, default=Path(__file__).resolve().parents[2] / "data/regions")
    options = parser.parse_args()
    found = list(problems(options.regions / options.region / "ground_color", options.region))
    print("\n".join(found[:20]) or "Sem problemas.")
    sys.exit(1 if found else 0)


if __name__ == "__main__":
    main()
