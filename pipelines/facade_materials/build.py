import io
import sys
import urllib.request
import zipfile
from pathlib import Path

import numpy
from PIL import Image

SIZE = 512
OUTPUT = Path(__file__).resolve().parents[2] / "assets" / "facades" / "pbr"
ADDRESS = "https://ambientcg.com/get?file={}_1K-JPG.zip"
MATERIALS = {
    "plaster": ("PaintedPlaster017", 0.0),
    "ceramic": ("Tiles132A", 0.0),
    "metal": ("CorrugatedSteel005", 0.0),
    "brick": ("Bricks059", 0.3),
    "concrete": ("Concrete034", 0.0),
    "wood": ("Wood049", 0.35),
}


def download(asset):
    request = urllib.request.Request(ADDRESS.format(asset), headers={"User-Agent": "facade-materials/1.0"})
    with urllib.request.urlopen(request, timeout=300) as response:
        return zipfile.ZipFile(io.BytesIO(response.read()))


def read(archive, suffix, mode, fallback):
    for name in archive.namelist():
        if name.endswith(suffix):
            image = Image.open(io.BytesIO(archive.read(name))).convert(mode)
            return numpy.asarray(image.resize((SIZE, SIZE), Image.LANCZOS), dtype=numpy.float64) / 255.0
    channels = len(fallback)
    return numpy.broadcast_to(numpy.array(fallback), (SIZE, SIZE, channels)).squeeze()


def linear(value):
    return numpy.where(value <= 0.04045, value / 12.92, ((value + 0.055) / 1.055) ** 2.4)


def encoded(value):
    return numpy.where(value <= 0.0031308, value * 12.92, 1.055 * value ** (1 / 2.4) - 0.055)


def albedo(color, keeps_hue):
    light = linear(color)
    grey = light @ numpy.array([0.2126, 0.7152, 0.0722])
    mixed = grey[..., None] * (1.0 - keeps_hue) + light * keeps_hue
    mean = (mixed @ numpy.array([0.2126, 0.7152, 0.0722])).mean()
    return encoded(numpy.clip(mixed / mean * 0.5, 0.0, 1.0))


def save(name, pixels):
    data = (numpy.clip(pixels, 0.0, 1.0) * 255.0 + 0.5).astype(numpy.uint8)
    Image.fromarray(data).save(OUTPUT / name, optimize=True)


def main():
    OUTPUT.mkdir(parents=True, exist_ok=True)
    for name, (asset, keeps_hue) in MATERIALS.items():
        archive = download(asset)
        color = read(archive, "_Color.jpg", "RGB", [0.5, 0.5, 0.5])
        normal = read(archive, "_NormalGL.jpg", "RGB", [0.5, 0.5, 1.0])
        roughness = read(archive, "_Roughness.jpg", "L", [0.8])
        occlusion = read(archive, "_AmbientOcclusion.jpg", "L", [1.0])
        save(f"{name}_albedo.png", albedo(color, keeps_hue))
        save(f"{name}_surface.png", numpy.dstack([normal[..., 0], normal[..., 1], roughness, occlusion]))
        print(name, asset)


if __name__ == "__main__":
    sys.exit(main())
