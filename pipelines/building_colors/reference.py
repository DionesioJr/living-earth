# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "scipy>=1.14"]
# ///
import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

import numpy
import rasterio
from affine import Affine
from rasterio.enums import Resampling
from rasterio.vrt import WarpedVRT
from rasterio.warp import transform_bounds
from scipy import ndimage

from scenes import CBERS_SCENES, CRS, REGIONS, SENTINEL_SCENES, cbers_url, sentinel_url

PIXEL_M = 20.0
BANDS = ("B04", "B03", "B02", "B08")
CLEAR_CLASSES = (2, 4, 5, 6, 7)
REFLECTANCE = 1e-4
BRIGHTNESS_STEPS = (0.02, 0.05, 0.07, 0.09, 0.11, 0.13, 0.15, 0.18, 0.22, 0.35)
STEP_SAMPLES = 60_000
LAND_NEAR_INFRARED = 0.12
MASK_MARGIN_PIXELS = 4
HAZE_RADIUS_PIXELS = 40
SATURATED = 250


def reference_grid(region: str) -> tuple[Affine, int, int]:
    west, south, east, north = transform_bounds("EPSG:4326", CRS, *REGIONS[region])
    left, top = west // PIXEL_M * PIXEL_M, (north // PIXEL_M + 1) * PIXEL_M
    width, height = int((east - left) / PIXEL_M) + 1, int((top - south) / PIXEL_M) + 1
    return Affine(PIXEL_M, 0, left, 0, -PIXEL_M, top), width, height


def read_on_grid(url: str, region: str, resampling: Resampling, **reduced: int) -> numpy.ndarray:
    transform, width, height = reference_grid(region)
    grid = {"crs": CRS, "transform": transform, "width": width, "height": height}
    with rasterio.open(url, **reduced) as source, WarpedVRT(source, resampling=resampling, **grid) as view:
        return view.read()


def read_sentinel(region: str, scene: str) -> numpy.ndarray:
    classes = read_on_grid(sentinel_url(scene, "SCL"), region, Resampling.nearest)[0]
    clear = ndimage.binary_erosion(numpy.isin(classes, CLEAR_CLASSES), iterations=MASK_MARGIN_PIXELS)
    bands = [read_on_grid(sentinel_url(scene, band), region, Resampling.average, overview_level=0)[0] for band in BANDS]
    values = numpy.stack(bands).astype(numpy.float32) * REFLECTANCE
    values[:, ~clear | (values.min(axis=0) <= 0)] = numpy.nan
    return values


def median_reference(region: str) -> numpy.ndarray:
    with ThreadPoolExecutor(4) as readers:
        scenes = list(readers.map(lambda scene: read_sentinel(region, scene), SENTINEL_SCENES[region]))
    return numpy.stack([numpy.nanmedian([scene[band] for scene in scenes], axis=0) for band in range(4)])


def smooth(values: numpy.ndarray, valid: numpy.ndarray) -> numpy.ndarray:
    weight = ndimage.gaussian_filter(valid.astype(numpy.float32), HAZE_RADIUS_PIXELS)
    total = ndimage.gaussian_filter(numpy.where(valid, values, 0).astype(numpy.float32), HAZE_RADIUS_PIXELS)
    return total / numpy.maximum(weight, 1e-3)


def read_cbers(region: str, scene: str, folder: Path) -> numpy.ndarray:
    path = folder / f"reduced_{scene}.npy"
    if not path.exists():
        numpy.save(path, read_on_grid(cbers_url(scene), region, Resampling.average, overview_level=2))
    return numpy.load(path)


def fit_band(source: numpy.ndarray, target: numpy.ndarray) -> tuple[float, float]:
    gain = target.std() / source.std()
    return gain, target.mean() - gain * source.mean()


def balanced_sample(brightness: numpy.ndarray, allowed: numpy.ndarray) -> numpy.ndarray:
    generator = numpy.random.default_rng(0)
    chosen = numpy.zeros(brightness.shape, dtype=bool)
    for low, high in zip(BRIGHTNESS_STEPS, BRIGHTNESS_STEPS[1:]):
        positions = numpy.flatnonzero(allowed & (brightness >= low) & (brightness < high))
        if len(positions) > STEP_SAMPLES:
            positions = generator.choice(positions, STEP_SAMPLES, replace=False)
        chosen.ravel()[positions] = True
    return chosen


def calibrate(scene: str, reference: numpy.ndarray, original: numpy.ndarray) -> dict:
    covered = (original.min(axis=0) > 0) & numpy.isfinite(reference[:3]).all(axis=0)
    usable = covered & (original.max(axis=0) < SATURATED)
    image = numpy.stack([ndimage.uniform_filter(band.astype(numpy.float32), 3) for band in original])
    target = numpy.stack([ndimage.uniform_filter(numpy.nan_to_num(band), 3) for band in reference[:3]])
    usable = ndimage.binary_erosion(usable)
    brightness = target.mean(axis=0)
    sample = balanced_sample(brightness, usable & (reference[3] > LAND_NEAR_INFRARED))
    seen, wanted = image[:, sample], target[:, sample]
    level = wanted.mean(axis=0)
    kept = numpy.zeros(level.shape, dtype=bool)
    for low, high in zip(BRIGHTNESS_STEPS, BRIGHTNESS_STEPS[1:]):
        inside = (level >= low) & (level < high)
        if inside.any():
            usual = numpy.median(seen[:, inside].mean(axis=0))
            kept |= inside & (numpy.abs(seen.mean(axis=0) - usual) < 0.25 * usual)
    for _ in range(12):
        fits = numpy.array([fit_band(seen[band, kept], wanted[band, kept]) for band in range(3)])
        excess = (fits[:, :1] * seen + fits[:, 1:]).mean(axis=0) - level
        kept = numpy.abs(excess) < 0.015 + 0.2 * level
    predicted = fits[:, 0, None, None] * image + fits[:, 1, None, None]
    excess = predicted.mean(axis=0) - brightness
    blocked = covered & ((excess > 0.03 + 0.5 * brightness) | (excess < -0.015 - 0.3 * brightness))
    blocked = ndimage.binary_opening(blocked, iterations=1)
    blocked = ndimage.binary_dilation(blocked, iterations=MASK_MARGIN_PIXELS)
    clear = covered & ~blocked
    steady = clear & usable & (numpy.abs(excess) < 0.02 + 0.25 * brightness)
    haze = numpy.stack([smooth(target[band] - predicted[band], steady) for band in range(3)])
    corrected = predicted + haze
    city = clear & usable & (brightness > 0.10) & (reference[3] > LAND_NEAR_INFRARED)
    errors = numpy.abs(corrected - target)[:, city].mean(axis=1)
    correlation = [float(numpy.corrcoef(corrected[band][city], target[band][city])[0, 1]) for band in range(3)]
    warmth = [(bands[0] - bands[2])[city].std() for bands in (corrected, target)]
    share = clear[covered].mean()
    print(
        f"{scene}: limpo {share:.1%}, ganho {fits[:, 0].round(5)}, erro médio {errors.round(4)}, "
        f"correlação {numpy.round(correlation, 3)}, variação de matiz {warmth[0] / warmth[1]:.2f}",
        flush=True,
    )
    return {"gain": fits.astype(numpy.float32), "haze": haze.astype(numpy.float16), "clear": clear}


def calibration_path(folder: Path, scene: str) -> Path:
    return folder / f"calibration_{scene}.npz"


def main() -> None:
    parser = argparse.ArgumentParser(description="Monta a referência de cor do Sentinel-2 e calibra as cenas do CBERS-4A.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--cache", type=Path, required=True, help="pasta de arquivos intermediários")
    options = parser.parse_args()
    folder = options.cache / options.region
    folder.mkdir(parents=True, exist_ok=True)
    path = folder / "reference.npz"
    if not path.exists():
        reference = median_reference(options.region)
        numpy.savez_compressed(path, reference=reference.astype(numpy.float16))
        print(f"Referência: {numpy.isfinite(reference[0]).mean():.1%} da área com imagem limpa", flush=True)
    reference = numpy.load(path)["reference"].astype(numpy.float32)
    pending = [scene for scene in CBERS_SCENES[options.region] if not calibration_path(folder, scene).exists()]
    with ThreadPoolExecutor(1) as readers:
        images = {readers.submit(read_cbers, options.region, scene, folder): scene for scene in pending}
        for job in as_completed(images):
            scene = images[job]
            numpy.savez_compressed(calibration_path(folder, scene), **calibrate(scene, reference, job.result()))


if __name__ == "__main__":
    main()
