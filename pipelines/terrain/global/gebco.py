import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import rasterio
from rasterio.windows import Window


class GebcoArchive:
    def __init__(self, archive: Path):
        with zipfile.ZipFile(archive) as contents:
            names = [name for name in contents.namelist() if name.endswith(".tif")]
        datasets = [rasterio.open(f"zip+file://{archive.resolve()}!{name}") for name in names]
        self.tile_height, self.tile_width = datasets[0].shape
        self.height = self.tile_height * 2
        self.width = self.tile_width * 4
        self.tiles = {}
        for dataset in datasets:
            row = round((90 - dataset.bounds.top) / 90)
            column = round((dataset.bounds.left + 180) / 90)
            if dataset.shape != (self.tile_height, self.tile_width) or dataset.dtypes != ("int16",):
                raise SystemExit(f"Formato inesperado: {dataset.name}")
            if not np.allclose(dataset.bounds, (column * 90 - 180, -row * 90, column * 90 - 90, 90 - row * 90)):
                raise SystemExit(f"Limites geográficos inesperados: {dataset.name}")
            self.tiles[row, column] = dataset
        if len(self.tiles) != 8:
            raise SystemExit(f"Esperados 8 arquivos GeoTIFF, encontrados {len(self.tiles)}.")

    def read(self, first_row: int, end_row: int, first_column: int = 0, end_column: int | None = None) -> np.ndarray:
        end_column = self.width if end_column is None else end_column
        output = np.empty((end_row - first_row, end_column - first_column), np.int16)

        def read_column(column: int) -> None:
            left = max(first_column, column * self.tile_width)
            right = min(end_column, (column + 1) * self.tile_width)
            for row in (0, 1):
                top = max(first_row, row * self.tile_height)
                bottom = min(end_row, (row + 1) * self.tile_height)
                if top >= bottom or left >= right:
                    continue
                dataset = self.tiles[row, column]
                window = Window(left - column * self.tile_width, top - row * self.tile_height, right - left, bottom - top)
                values = dataset.read(1, window=window)
                if dataset.nodata is not None and (values == dataset.nodata).any():
                    raise SystemExit(f"Há células sem dado em {dataset.name}")
                output[top - first_row : bottom - first_row, left - first_column : right - first_column] = values

        with ThreadPoolExecutor(4) as pool:
            list(pool.map(read_column, range(4)))
        return output
