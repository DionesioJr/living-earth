# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "pillow>=11"]
# ///
import argparse
import json
import os
import urllib.request
from pathlib import Path

import numpy
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SOURCE = Path(os.environ.get("EARTH_STREET_MATERIALS", ROOT / "data/source/street_materials"))
OUTPUT = ROOT / "assets/streets"
API = "https://api.polyhaven.com/files"
CLIENT = "earth-street-materials-pipeline/1.0"
SIZE = 512
MEAN_LINEAR = 0.216
LAYERS = (
    ("asphalt", "asphalt_04", 4.04),
    ("concrete", "concrete_floor_worn_001", 3.0),
    ("sett", "cobblestone_floor_001", 2.4),
    ("sett_fan", "patterned_cobblestone", 2.5),
    ("earth", "dirt_floor", 2.07),
    ("gravel", "gravel_floor_02", 2.0),
)
MAPS = {"color": "Diffuse", "normal": "nor_gl", "height": "Displacement"}


def fetch(url: str) -> bytes:
    request = urllib.request.Request(url, headers={"User-Agent": CLIENT})
    with urllib.request.urlopen(request, timeout=120) as response:
        return response.read()


def download(asset: str) -> dict[str, Path]:
    paths = {name: SOURCE / f"{asset}_{name}.png" for name in MAPS}
    missing = [name for name, path in paths.items() if not path.exists()]
    if missing:
        SOURCE.mkdir(parents=True, exist_ok=True)
        files = json.loads(fetch(f"{API}/{asset}"))
        for name in missing:
            paths[name].write_bytes(fetch(files[MAPS[name]]["1k"]["png"]["url"]))
    return paths


def resized(path: Path, mode: str) -> numpy.ndarray:
    image = Image.open(path)
    if image.mode.startswith("I"):
        image = Image.fromarray((numpy.asarray(image, dtype=numpy.float64) / 257).astype(numpy.uint8))
    return numpy.asarray(image.convert(mode).resize((SIZE, SIZE), Image.Resampling.LANCZOS), dtype=numpy.float64) / 255


def to_linear(color: numpy.ndarray) -> numpy.ndarray:
    return numpy.where(color <= 0.04045, color / 12.92, ((color + 0.055) / 1.055) ** 2.4)


def to_srgb(color: numpy.ndarray) -> numpy.ndarray:
    return numpy.where(color <= 0.0031308, color * 12.92, 1.055 * color ** (1 / 2.4) - 0.055)


def level(color: numpy.ndarray) -> numpy.ndarray:
    linear = to_linear(color)
    luminance = linear @ (0.2126, 0.7152, 0.0722)
    return to_srgb(numpy.clip(linear * MEAN_LINEAR / luminance.mean(), 0, 1))


def stretch(height: numpy.ndarray) -> numpy.ndarray:
    low, high = numpy.percentile(height, (1, 99))
    return numpy.clip((height - low) / max(high - low, 1e-6), 0, 1)


def quantized(values: numpy.ndarray, step: int) -> numpy.ndarray:
    return (numpy.clip(numpy.round(values * 255 / step) * step, 0, 255)).astype(numpy.uint8)


def main() -> None:
    argparse.ArgumentParser(description="Monta as texturas de chão das ruas.").parse_args()
    colors, normals = [], []
    for name, asset, metres in LAYERS:
        paths = download(asset)
        color = level(resized(paths["color"], "RGB"))
        height = stretch(resized(paths["height"], "L"))
        colors.append(numpy.dstack([quantized(color, 4), quantized(height, 8)]))
        normals.append(quantized(resized(paths["normal"], "RGB"), 4))
        print(f"{name}: {asset}, {metres} m por repetição", flush=True)
    OUTPUT.mkdir(parents=True, exist_ok=True)
    Image.fromarray(numpy.vstack(colors), "RGBA").save(OUTPUT / "color.png", optimize=True)
    Image.fromarray(numpy.vstack(normals), "RGB").save(OUTPUT / "normal.png", optimize=True)


if __name__ == "__main__":
    main()
