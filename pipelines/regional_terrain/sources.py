import zipfile

import numpy as np
import rasterio
from rasterio.windows import Window

from regions import DATA, Region

COPERNICUS = DATA / "source/copernicus_glo30"
GEBCO = DATA / "source/gebco_2026/gebco_2026_geotiff.zip"

CELL_PIXELS = 3600
GEBCO_CELLS_PER_DEGREE = 240
OCEAN = 1


def read_copernicus(region: Region) -> tuple[np.ndarray, np.ndarray]:
    shape = region.cell_rows * CELL_PIXELS, region.cell_columns * CELL_PIXELS
    heights = np.zeros(shape, np.float32)
    land = np.zeros(shape, bool)
    for row in range(region.cell_rows):
        for column in range(region.cell_columns):
            name = f"Copernicus_DSM_COG_10_{region.cell(row, column)}"
            path = COPERNICUS / f"{name}_DEM.tif"
            if region.cell(row, column) in region.ocean_cells:
                print(f"{name}: célula só de oceano", flush=True)
                continue
            if not path.exists():
                raise SystemExit(f"{name}: célula não baixada, rode download.py para a região")
            target = np.s_[
                row * CELL_PIXELS : (row + 1) * CELL_PIXELS, column * CELL_PIXELS : (column + 1) * CELL_PIXELS
            ]
            with rasterio.open(path) as dem, rasterio.open(COPERNICUS / f"{name}_WBM.tif") as water:
                corner = (region.west + column - 0.5 / CELL_PIXELS, region.north - row + 0.5 / CELL_PIXELS)
                if dem.shape != (CELL_PIXELS, CELL_PIXELS) or not np.allclose(dem.transform * (0, 0), corner, atol=1e-9):
                    raise SystemExit(f"Georreferência inesperada: {name}")
                if water.shape != dem.shape or not water.transform.almost_equals(dem.transform, 1e-9):
                    raise SystemExit(f"Máscara de água fora da grade: {name}")
                heights[target] = dem.read(1)
                land[target] = water.read(1) != OCEAN
    if not np.isfinite(heights).all():
        raise SystemExit("Há alturas inválidas no Copernicus.")
    return heights, land


def read_gebco(region: Region) -> tuple[np.ndarray, float, float]:
    west, east = region.west - 0.25, region.west + region.cell_columns + 0.25
    north, south = region.north + 0.25, region.north - region.cell_rows - 0.25
    with zipfile.ZipFile(GEBCO) as contents:
        names = [name for name in contents.namelist() if name.endswith(".tif")]
    for name in names:
        with rasterio.open(f"zip+file://{GEBCO}!{name}") as dataset:
            bounds = dataset.bounds
            if not (bounds.left <= west and bounds.right >= east and bounds.top >= north and bounds.bottom <= south):
                continue
            first_column = round((west - bounds.left) * GEBCO_CELLS_PER_DEGREE)
            first_row = round((bounds.top - north) * GEBCO_CELLS_PER_DEGREE)
            window = Window(
                first_column,
                first_row,
                round((east - west) * GEBCO_CELLS_PER_DEGREE),
                round((north - south) * GEBCO_CELLS_PER_DEGREE),
            )
            values = dataset.read(1, window=window)
            if dataset.nodata is not None and (values == dataset.nodata).any():
                raise SystemExit("Há células sem dado no GEBCO.")
            return values.astype(np.float32), north, west
    raise SystemExit("Nenhum arquivo do GEBCO cobre a região.")


def sample(grid: np.ndarray, rows: np.ndarray, columns: np.ndarray) -> np.ndarray:
    top = np.clip(np.floor(rows).astype(int), 0, grid.shape[0] - 2)
    left = np.clip(np.floor(columns).astype(int), 0, grid.shape[1] - 2)
    down = (rows - top).astype(np.float32)[:, None]
    right = (columns - left).astype(np.float32)
    upper, lower = grid[top], grid[top + 1]
    vertical = upper * (1 - down) + lower * down
    return vertical[:, left] * (1 - right) + vertical[:, left + 1] * right


def sample_gebco(
    gebco: tuple[np.ndarray, float, float], latitudes: np.ndarray, longitudes: np.ndarray
) -> np.ndarray:
    grid, north, west = gebco
    rows = (north - latitudes) * GEBCO_CELLS_PER_DEGREE - 0.5
    columns = (longitudes - west) * GEBCO_CELLS_PER_DEGREE - 0.5
    return sample(grid, rows, columns)
