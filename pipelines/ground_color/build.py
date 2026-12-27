# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy>=2", "pillow>=11", "pyproj>=3.7", "rasterio>=1.4", "scipy>=1.14", "shapely>=2.1"]
# ///
import argparse
import json
import shutil
import zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy
from PIL import Image

from compose import Calibration, encoded, ground_block, thinned
from grid import CLASS_PIXELS, FINE_LEVEL, REGIONS, TILE_PIXELS, Area
from masks import Sources
from scenes import CBERS_SCENES
from scenes_cache import cached_scene, measured_shift

QUALITY = 84
WORKERS = 4
TO_LINEAR = numpy.where(
    numpy.arange(256) / 255 <= 0.04045,
    numpy.arange(256) / 255 / 12.92,
    ((numpy.arange(256) / 255 + 0.055) / 1.055) ** 2.4,
).astype(numpy.float32)


def shifts_of(area: Area, sources: Sources, images: dict, work: Path) -> dict:
    path = work / "shifts.json"
    if area.name == "fine":
        rows, columns = slice(0, area.height), slice(0, area.width)
        buildings = sources.building_mask(area, rows, columns)
        found = {scene: measured_shift(image, buildings) for scene, image in images.items()}
        path.write_text(json.dumps(found))
        return found
    fine = json.loads(path.read_text())
    return {scene: (round(row / 4), round(column / 4)) for scene, (row, column) in fine.items()}


def composed(area: Area, sources: Sources, calibration: Calibration, work: Path) -> tuple[numpy.ndarray, numpy.ndarray]:
    color_path, class_path = work / f"{area.name}_color.npy", work / f"{area.name}_class.npy"
    if class_path.exists():
        return numpy.load(color_path, mmap_mode="r"), numpy.load(class_path, mmap_mode="r")
    images = {scene: cached_scene(area, scene, work) for scene in calibration.scenes}
    shifts = shifts_of(area, sources, images, work)
    color = numpy.lib.format.open_memmap(color_path, "w+", numpy.uint8, (3, area.height, area.width))
    partial = class_path.with_name("partial_" + class_path.name)
    classes = numpy.lib.format.open_memmap(partial, "w+", numpy.uint8, (area.height, area.width))
    totals: dict[str, int] = {}
    with ThreadPoolExecutor(WORKERS) as pool:
        blocks = list(area.blocks())
        made = pool.map(lambda block: ground_block(area, sources, calibration, images, shifts, block), blocks)
        for number, ((rows, columns), (values, kinds, counted)) in enumerate(zip(blocks, made)):
            color[:, rows, columns] = encoded(values)
            classes[rows, columns] = kinds
            for name, amount in counted.items():
                totals[name] = totals.get(name, 0) + amount
            print(f"{area.name}: bloco {number + 1} de {len(blocks)}", flush=True)
    shares = {name: round(amount / (area.width * area.height), 3) for name, amount in totals.items()}
    print(f"{area.name}: partes da área {shares}", flush=True)
    (work / f"{area.name}_shares.json").write_text(json.dumps(shares, ensure_ascii=False))
    color.flush()
    classes.flush()
    partial.replace(class_path)
    return numpy.load(color_path, mmap_mode="r"), numpy.load(class_path, mmap_mode="r")


def halved(color: numpy.ndarray) -> numpy.ndarray:
    height, width = color.shape[1] // 2, color.shape[2] // 2
    result = numpy.empty((3, height, width), numpy.uint8)
    for top in range(0, height, 1024):
        part = TO_LINEAR[numpy.asarray(color[:, top * 2 : (top + 1024) * 2])]
        mean = part.reshape(3, -1, 2, width, 2).mean(axis=(2, 4))
        curve = numpy.where(mean <= 0.0031308, mean * 12.92, 1.055 * numpy.maximum(mean, 0.0031308) ** (1 / 2.4) - 0.055)
        result[:, top : top + 1024] = numpy.round(curve * 255)
    return result


def write_tiles(output: Path, level: int, first_x: int, first_y: int, color: numpy.ndarray) -> int:
    size = 0
    for row in range(color.shape[1] // TILE_PIXELS):
        for column in range(color.shape[2] // TILE_PIXELS):
            tile = color[:, row * TILE_PIXELS : (row + 1) * TILE_PIXELS, column * TILE_PIXELS : (column + 1) * TILE_PIXELS]
            folder = output / str(level) / str(first_x + column)
            folder.mkdir(parents=True, exist_ok=True)
            path = folder / f"{first_y + row}.jpg"
            Image.fromarray(numpy.moveaxis(numpy.asarray(tile), 0, -1)).save(path, quality=QUALITY)
            size += path.stat().st_size
    return size


def write_classes(output: Path, area: Area, classes: numpy.ndarray) -> int:
    first_x, first_y, last_x, last_y = area.tiles
    size = 0
    for row in range(last_y - first_y):
        for column in range(last_x - first_x):
            tile = classes[row * TILE_PIXELS : (row + 1) * TILE_PIXELS, column * TILE_PIXELS : (column + 1) * TILE_PIXELS]
            content = zlib.compress(thinned(numpy.asarray(tile)).tobytes(), 9)
            (output / str(FINE_LEVEL) / str(first_x + column) / f"{first_y + row}.class").write_bytes(content)
            size += len(content)
    return size


INLAND_SOURCE = (
    "CBERS-4A/WPM fused 2 m images of INPE calibrated with the median of Sentinel-2 L2A clear reflectance (only the "
    "10 m Sentinel-2 median where no clear CBERS image exists); building footprints, canopy of 2 m or more (Meta and "
    "WRI Canopy Height Maps v2), water and shadow pixels removed and filled from the nearest ground; reflectance times "
    "2 in sRGB; class estimated from the colour and ESA WorldCover 2021"
)


def described(region: str, fine: Area, far: Area) -> dict:
    found = describe(region, fine, far)
    return found if region == "recife" else found | {"source": INLAND_SOURCE}


def describe(region: str, fine: Area, far: Area) -> dict:
    return {
        "source": (
            "CBERS-4A/WPM fused 2 m images of INPE (3 dates) calibrated with the median of Sentinel-2 L2A clear "
            "reflectance; building footprints, canopy of 2 m or more (Meta and WRI Canopy Height Maps v2), water and "
            "shadow pixels removed and filled from the nearest ground; canopy farther than 28 m from any ground keeps "
            "the observed colour; reflectance times 2 in sRGB; class from the colour, ESA WorldCover 2021 and the beach "
            "sand mask"
        ),
        "attribution": (
            "Cor do chão: CBERS-4A/WPM, INPE (CC BY 4.0), modificada; dados Copernicus Sentinel modificados 2024-2026"
        ),
        "license": "CC-BY-4.0; Copernicus Sentinel; ODbL-1.0; detail textures CC0-1.0 (ambientCG)",
        "image_dates": sorted(f"{s[:4]}-{s[4:6]}-{s[6:8]}" for s in CBERS_SCENES[region]),
        "tile_pixels": TILE_PIXELS,
        "class_pixels": CLASS_PIXELS,
        "classes": ["grass", "soil", "concrete", "sand", "asphalt"],
        "fine_level": fine.level,
        "far_level": far.level,
        "fine_bounds": fine.bounds(),
        "bounds": far.bounds(),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera a cor real do chão de uma região.")
    parser.add_argument("--region", default="recife", choices=REGIONS)
    parser.add_argument("--data", type=Path, required=True, help="pasta de dados lida")
    parser.add_argument("--work", type=Path, required=True, help="pasta com a referência e as calibrações")
    parser.add_argument("--output", type=Path, required=True, help="pasta de regiões onde gravar")
    options = parser.parse_args()
    fine, far = Area(options.region, "fine"), Area(options.region, "far")
    calibration = Calibration(options.region, options.work)
    sources = Sources(options.data, options.region)
    sources.load_buildings()
    kept = options.work / f"composed_fine_{options.region}.npz"
    if kept.exists():
        with numpy.load(kept) as stored:
            fine_color, fine_classes = stored["color"], stored["classes"]
    else:
        fine_color, fine_classes = composed(fine, sources, calibration, options.work)
        numpy.savez(kept, color=fine_color, classes=fine_classes)
    far_color, _ = composed(far, sources, calibration, options.work)
    output = options.output / options.region / "ground_color"
    for level in (fine.level, fine.level - 1, far.level):
        shutil.rmtree(output / str(level), ignore_errors=True)
    size = write_tiles(output, fine.level, fine.tiles[0], fine.tiles[1], fine_color)
    size += write_classes(output, fine, fine_classes)
    middle = halved(fine_color)
    size += write_tiles(output, fine.level - 1, fine.tiles[0] // 2, fine.tiles[1] // 2, middle)
    coarse = halved(middle)
    far_color = numpy.array(far_color)
    top = fine.tiles[1] // 4 - far.tiles[1], fine.tiles[0] // 4 - far.tiles[0]
    row, column = top[0] * TILE_PIXELS, top[1] * TILE_PIXELS
    far_color[:, row : row + coarse.shape[1], column : column + coarse.shape[2]] = coarse
    size += write_tiles(output, far.level, far.tiles[0], far.tiles[1], far_color)
    (output / "metadata.json").write_text(json.dumps(described(options.region, fine, far), indent=2, ensure_ascii=False) + "\n")
    print(f"Chão gravado em {output}: {size / 1e6:.1f} MB", flush=True)


if __name__ == "__main__":
    main()
