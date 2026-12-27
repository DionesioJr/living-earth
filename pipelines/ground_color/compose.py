from pathlib import Path

import numpy
from rasterio.enums import Resampling
from rasterio.warp import reproject
from scipy import ndimage

from grid import CLASS_PIXELS, MARGIN_PIXELS, TILE_PIXELS, Area

from colors import displayed
from masks import TREE_HEIGHT_M, VEGETATION_CLASSES, WATER_CLASS, Sources, shadows
from reference import reference_grid
from scenes import CBERS_SCENES, CRS

WATER_NEAR_INFRARED = 0.07
FARTHEST_CANOPY_FILL_M = 28.0
BRIGHTEST_GROUND = 0.27
BLUEST_GROUND = 1.15
BUILDING_MARGIN_PIXELS = 3
FILL_MEDIAN = 7
FILL_BLUR = 2.5
SPECKLE_BLUR = 0.6
GREEN_EXCESS = 0.06
NEUTRAL_SATURATION = 0.2
CONCRETE_BRIGHTNESS = 0.1
GRASS, SOIL, CONCRETE, SAND, ASPHALT = range(5)


class Calibration:
    def __init__(self, region: str, work: Path):
        self.transform = reference_grid(region)[0]
        with numpy.load(work / region / "reference.npz") as stored:
            self.reference = stored["reference"].astype(numpy.float32)
        self.scenes = {}
        for scene in CBERS_SCENES[region]:
            with numpy.load(work / region / f"calibration_{scene}.npz") as stored:
                self.scenes[scene] = (stored["gain"], stored["haze"].astype(numpy.float32), stored["clear"])

    def warped(self, values: numpy.ndarray, area: Area, rows: slice, columns: slice, resampling: Resampling) -> numpy.ndarray:
        shape = rows.stop - rows.start, columns.stop - columns.start
        found = numpy.full((*values.shape[:-2], *shape), numpy.nan, numpy.float32)
        reproject(
            values.astype(numpy.float32),
            found,
            src_transform=self.transform,
            src_crs=CRS,
            dst_transform=area.transform * area.transform.translation(columns.start, rows.start),
            dst_crs="EPSG:4326",
            resampling=resampling,
        )
        return found


def shifted(image: numpy.ndarray, rows: slice, columns: slice, shift: tuple[int, int]) -> numpy.ndarray:
    down = numpy.clip(numpy.arange(rows.start, rows.stop) + shift[0], 0, image.shape[1] - 1)
    across = numpy.clip(numpy.arange(columns.start, columns.stop) + shift[1], 0, image.shape[2] - 1)
    return numpy.stack([band[numpy.ix_(down, across)] for band in image])


def widened(part: slice, limit: int) -> slice:
    return slice(max(part.start - MARGIN_PIXELS, 0), min(part.stop + MARGIN_PIXELS, limit))


def observed(area: Area, calibration: Calibration, images: dict, shifts: dict, rows: slice, columns: slice):
    if not calibration.scenes:
        return numpy.full((3, rows.stop - rows.start, columns.stop - columns.start), numpy.nan, numpy.float32)
    looks = []
    for scene, (gain, haze, clear) in calibration.scenes.items():
        values = shifted(images[scene], rows, columns, shifts[scene]).astype(numpy.float32)
        usable = values.min(axis=0) > 0
        usable &= calibration.warped(clear, area, rows, columns, Resampling.nearest) > 0.5
        values *= gain[:, 0, None, None]
        values += gain[:, 1, None, None]
        values += numpy.nan_to_num(calibration.warped(haze, area, rows, columns, Resampling.bilinear))
        values[:, ~usable] = numpy.nan
        looks.append(values)
    looks = numpy.sort(numpy.stack(looks), axis=0)
    count = numpy.isfinite(looks).sum(axis=0)
    low = numpy.take_along_axis(looks, numpy.maximum(count - 1, 0)[None] // 2, axis=0)[0]
    high = numpy.take_along_axis(looks, (count // 2)[None], axis=0)[0]
    return (low + high) / 2


def ground_block(area: Area, sources: Sources, calibration: Calibration, images: dict, shifts: dict, block: tuple):
    rows, columns = block
    wide_rows, wide_columns = widened(rows, area.height), widened(columns, area.width)
    inner = slice(rows.start - wide_rows.start, rows.stop - wide_rows.start)
    across = slice(columns.start - wide_columns.start, columns.stop - wide_columns.start)
    color = observed(area, calibration, images, shifts, wide_rows, wide_columns)
    reference = calibration.warped(calibration.reference, area, wide_rows, wide_columns, Resampling.bilinear)
    color = numpy.where(numpy.isfinite(color), color, reference[:3])
    finite = numpy.isfinite(color).all(axis=0)
    color = numpy.nan_to_num(color).clip(0, 1)
    pixel_m = area.pixel * 111_000
    buildings = sources.building_mask(area, wide_rows, wide_columns)
    buildings = ndimage.binary_dilation(buildings, iterations=BUILDING_MARGIN_PIXELS if area.name == "fine" else 1)
    trees_resampling = Resampling.nearest if area.name == "fine" else Resampling.average
    trees = sources.on_grid(sources.canopy, area, wide_rows, wide_columns, trees_resampling) >= TREE_HEIGHT_M
    covers = sources.on_grid(sources.land_cover, area, wide_rows, wide_columns, Resampling.nearest)
    water = (covers == WATER_CLASS) | (reference[3] < WATER_NEAR_INFRARED)
    brightness = color.mean(axis=0)
    shade = shadows(brightness)
    sand = numpy.zeros_like(water)
    if sources.sand.exists():
        sand = sources.on_grid(sources.sand, area, wide_rows, wide_columns, Resampling.nearest) > 0
    painted = (color[2] > BLUEST_GROUND * color[0]) | ((brightness > BRIGHTEST_GROUND) & ~sand)
    ground = finite & ~(buildings | trees | water | shade | painted)
    if not ground.any():
        ground = finite
    distance, nearest = ndimage.distance_transform_edt(~ground, return_indices=True)
    filled = color[:, nearest[0], nearest[1]]
    filled = numpy.stack([ndimage.median_filter(band, FILL_MEDIAN) for band in filled])
    filled = numpy.stack([ndimage.gaussian_filter(band, FILL_BLUR) for band in filled])
    smooth = numpy.stack([ndimage.gaussian_filter(band, SPECKLE_BLUR) for band in color])
    seen_anyway = trees & ~buildings & ~shade & finite & (distance * pixel_m > FARTHEST_CANOPY_FILL_M)
    result = numpy.where(ground | seen_anyway, smooth, filled)
    plants = vegetation_like(result, reference, covers)
    classes = classify(result, plants, sand)
    share = {"prédio": buildings, "copa": trees, "água": water, "sombra": shade, "pintado": painted, "chão visto": ground}
    counted = {name: int(mask[inner, across].sum()) for name, mask in share.items()}
    return result[:, inner, across], classes[inner, across], counted


def vegetation_like(color: numpy.ndarray, reference: numpy.ndarray, covers: numpy.ndarray) -> numpy.ndarray:
    red, green, blue = color
    greenness = green - (red + blue) / 2
    index = (reference[3] - reference[0]) / numpy.maximum(reference[3] + reference[0], 1e-3)
    leafy = greenness > GREEN_EXCESS * color.mean(axis=0)
    mapped = numpy.isin(covers, VEGETATION_CLASSES) & (index > 0.4)
    return leafy | mapped


def classify(color: numpy.ndarray, plants: numpy.ndarray, sand: numpy.ndarray) -> numpy.ndarray:
    brightness = color.mean(axis=0)
    saturation = (color.max(axis=0) - color.min(axis=0)) / numpy.maximum(brightness, 1e-3)
    neutral = saturation < NEUTRAL_SATURATION
    classes = numpy.full(brightness.shape, SOIL, numpy.uint8)
    classes[neutral & (brightness >= CONCRETE_BRIGHTNESS)] = CONCRETE
    classes[neutral & (brightness < CONCRETE_BRIGHTNESS)] = ASPHALT
    classes[plants] = GRASS
    classes[sand] = SAND
    return classes


def encoded(color: numpy.ndarray) -> numpy.ndarray:
    linear = displayed(color)
    curve = numpy.where(linear <= 0.0031308, linear * 12.92, 1.055 * numpy.maximum(linear, 0.0031308) ** (1 / 2.4) - 0.055)
    return numpy.round(curve * 255).astype(numpy.uint8)


def thinned(classes: numpy.ndarray) -> numpy.ndarray:
    step = TILE_PIXELS // CLASS_PIXELS
    return classes[step // 2 :: step, step // 2 :: step]
