# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "pillow>=11", "scipy>=1.14"]
# ///
import argparse
import io
import urllib.request
import zipfile
from pathlib import Path

import numpy
from PIL import Image
from scipy import ndimage

MATERIALS = ("Grass001", "Ground048", "Concrete034", "Ground054", "Asphalt012")
ADDRESS = "https://ambientcg.com/get?file={name}_1K-JPG.zip"
CLIENT = "earth-ground-color-pipeline/1.0"
SIZE = 512
FLATTENED_PIXELS = 64
MEAN = 128
SPREAD = 36


def archive(name: str, folder: Path) -> Path:
    path = folder / f"{name}.zip"
    if not path.exists():
        request = urllib.request.Request(ADDRESS.format(name=name), headers={"User-Agent": CLIENT})
        with urllib.request.urlopen(request, timeout=300) as response:
            content = response.read()
        partial = path.with_name("partial_" + path.name)
        partial.write_bytes(content)
        partial.replace(path)
    return path


def grain(path: Path) -> numpy.ndarray:
    with zipfile.ZipFile(path) as content:
        name = next(entry for entry in content.namelist() if entry.endswith("_Color.jpg"))
        image = Image.open(io.BytesIO(content.read(name))).convert("L").resize((SIZE, SIZE), Image.Resampling.LANCZOS)
    values = numpy.asarray(image, numpy.float32)
    even = values / numpy.maximum(ndimage.gaussian_filter(values, FLATTENED_PIXELS, mode="wrap"), 1)
    even = (even - even.mean()) / max(even.std(), 1e-3)
    return numpy.clip(MEAN + SPREAD * even, 0, 255).astype(numpy.uint8)


def main() -> None:
    parser = argparse.ArgumentParser(description="Monta as texturas de detalhe do chão a partir do ambientCG.")
    parser.add_argument("--zips", type=Path, required=True, help="pasta dos arquivos baixados")
    parser.add_argument("--output", type=Path, required=True, help="pasta ground_color da região")
    options = parser.parse_args()
    options.zips.mkdir(parents=True, exist_ok=True)
    options.output.mkdir(parents=True, exist_ok=True)
    stacked = numpy.concatenate([grain(archive(name, options.zips)) for name in MATERIALS])
    path = options.output / "detail.png"
    Image.fromarray(stacked).save(path, optimize=True)
    print(f"Texturas gravadas em {path}: {path.stat().st_size / 1e6:.2f} MB")


if __name__ == "__main__":
    main()
