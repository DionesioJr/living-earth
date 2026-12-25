import json
import zlib
from pathlib import Path

import numpy
import rasterio
import shapely
from rasterio.enums import Resampling
from rasterio.features import rasterize
from rasterio.vrt import WarpedVRT
from rasterio.windows import Window
from scipy import ndimage

from grid import Area

TREE_HEIGHT_M = 2
WATER_CLASS = 80
VEGETATION_CLASSES = (10, 20, 30, 40, 90, 95)
LOWEST_SHADOW = 0.04
SHADOW_SHARE = 0.55
SHADOW_WINDOW = 31


class Sources:
    def __init__(self, data: Path, region: str):
        self.region = data / "regions" / region
        vegetation = data / "source/vegetation" / region
        self.canopy = vegetation / "canopy.tif"
        self.land_cover = vegetation / "land_cover.tif"
        self.sand = self.region / "ground_cover/sand.tif"
        self.buildings, self.tree = None, None

    def load_buildings(self) -> None:
        polygons = []
        for path in sorted((self.region / "buildings").glob("*/*.bin")):
            for building in json.loads(zlib.decompress(path.read_bytes()))["buildings"]:
                polygons.append(shapely.Polygon(building["rings"][0]))
        self.buildings = numpy.array(polygons, dtype=object)
        self.tree = shapely.STRtree(self.buildings)
        print(f"{len(polygons)} prédios", flush=True)

    def building_mask(self, area: Area, rows: slice, columns: slice) -> numpy.ndarray:
        transform = area.transform * area.transform.translation(columns.start, rows.start)
        shape = rows.stop - rows.start, columns.stop - columns.start
        west, north = transform * (0, 0)
        east, south = transform * (shape[1], shape[0])
        found = self.tree.query(shapely.box(west, south, east, north))
        if not len(found):
            return numpy.zeros(shape, bool)
        return rasterize(list(self.buildings[found]), shape, transform=transform, dtype=numpy.uint8).astype(bool)

    def on_grid(self, path: Path, area: Area, rows: slice, columns: slice, resampling: Resampling) -> numpy.ndarray:
        options = {"crs": "EPSG:4326", "transform": area.transform, "width": area.width, "height": area.height}
        with rasterio.open(path) as source, WarpedVRT(source, resampling=resampling, **options) as view:
            return view.read(1, window=Window.from_slices(rows, columns))


def shadows(brightness: numpy.ndarray) -> numpy.ndarray:
    usual = ndimage.uniform_filter(numpy.nan_to_num(brightness, nan=0.1), SHADOW_WINDOW)
    return (brightness < LOWEST_SHADOW) | (brightness < SHADOW_SHARE * usual)
