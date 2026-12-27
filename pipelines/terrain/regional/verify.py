# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "scipy>=1.14"]
# ///
import json
import zlib

import numpy as np

from build import MAX_LEVEL, MIN_LEVEL, TILE_CELLS, tile_range
from regions import Region, selected_region
from sources import CELL_PIXELS, read_copernicus, read_gebco, sample, sample_gebco

SAMPLES = TILE_CELLS + 1
SUMMIT_RADIUS = 0.003


def read_tile(region: Region, level: int, x: int, y: int) -> np.ndarray:
    content = zlib.decompress((region.output / str(level) / str(x) / f"{y}.bin").read_bytes())
    return np.frombuffer(content, "<i2").reshape(SAMPLES, SAMPLES)


def check_level(region: Region, level: int) -> bool:
    columns, rows = tile_range(region, level)
    expected = {(x, y) for x in columns for y in rows}
    folder = region.output / str(level)
    files = [path.relative_to(folder) for path in folder.rglob("*") if path.is_file()]
    present = {(int(path.parent.name), int(path.stem)) for path in files if path.suffix == ".bin"}
    if present != expected or len(files) != len(expected):
        print(f"Nível {level}: FALHA, {len(files)} arquivos, esperados {len(expected)}")
        return False
    tiles = {tile: read_tile(region, level, *tile) for tile in expected}
    pairs = divergent = 0
    for (x, y), tile in tiles.items():
        if (x + 1, y) in tiles:
            pairs += 1
            divergent += not np.array_equal(tile[:, -1], tiles[x + 1, y][:, 0])
        if (x, y + 1) in tiles:
            pairs += 1
            divergent += not np.array_equal(tile[-1], tiles[x, y + 1][0])
    print(
        f"Nível {level}: {len(tiles)} blocos completos, {pairs} bordas compartilhadas, {divergent} divergentes, "
        f"mínimo {min(tile.min() for tile in tiles.values())} m, máximo {max(tile.max() for tile in tiles.values())} m"
    )
    return divergent == 0


def tile_height(region: Region, level: int, latitude: float, longitude: float) -> float:
    nodes = TILE_CELLS * 2**level / 180
    row, column = (90 - latitude) * nodes, (longitude + 180) * nodes
    x, y = int(column // TILE_CELLS), int(row // TILE_CELLS)
    local = np.array([row - y * TILE_CELLS]), np.array([column - x * TILE_CELLS])
    return float(sample(read_tile(region, level, x, y).astype(np.float32), *local)[0, 0])


def compare_places(region: Region, heights: np.ndarray, land: np.ndarray) -> None:
    for name, (latitude, longitude) in region.places.items():
        row, column = (region.north - latitude) * CELL_PIXELS, (longitude - region.west) * CELL_PIXELS
        if land[round(row), round(column)]:
            source = "Copernicus"
            cell = heights[round(row), round(column)]
            value = float(sample(heights, np.array([row]), np.array([column]))[0, 0])
        else:
            source = "GEBCO"
            value = cell = float(sample_gebco(read_gebco(region), np.array([latitude]), np.array([longitude]))[0, 0])
        levels = ", ".join(
            f"nível {level} {tile_height(region, level, latitude, longitude):.1f}"
            for level in range(MIN_LEVEL, MAX_LEVEL + 1)
        )
        print(f"{name}: {source} pixel {cell:.2f} m, interpolado {value:.2f} m | {levels}")


def highest_source(region: Region, heights: np.ndarray, latitude: float, longitude: float) -> float:
    row, column = round((region.north - latitude) * CELL_PIXELS), round((longitude - region.west) * CELL_PIXELS)
    radius = round(SUMMIT_RADIUS * CELL_PIXELS)
    return float(heights[row - radius : row + radius + 1, column - radius : column + radius + 1].max())


def highest_published(region: Region, level: int, latitude: float, longitude: float) -> int:
    nodes = TILE_CELLS * 2**level / 180
    row, column = round((90 - latitude) * nodes), round((longitude + 180) * nodes)
    radius = round(SUMMIT_RADIUS * nodes)
    highest = []
    for y in range((row - radius) // TILE_CELLS, (row + radius) // TILE_CELLS + 1):
        for x in range((column - radius) // TILE_CELLS, (column + radius) // TILE_CELLS + 1):
            top, left = row - radius - y * TILE_CELLS, column - radius - x * TILE_CELLS
            window = np.s_[max(top, 0) : top + 2 * radius + 1, max(left, 0) : left + 2 * radius + 1]
            highest.append(int(read_tile(region, level, x, y)[window].max()))
    return max(highest)


def compare_summits(region: Region, heights: np.ndarray) -> None:
    for summit in region.summits:
        source = highest_source(region, heights, summit.latitude, summit.longitude)
        obtained = highest_published(region, MAX_LEVEL, summit.latitude, summit.longitude)
        print(
            f"{summit.name}: publicado {summit.published_height} m, Copernicus {source:.1f} m, "
            f"nível {MAX_LEVEL} {obtained} m, erro {obtained - summit.published_height:+.1f} m"
        )


def percentiles(values: np.ndarray) -> str:
    return ", ".join(f"p{p} {np.percentile(values, p):.1f}" for p in (5, 25, 50, 75, 95))


def report_coast(region: Region, heights: np.ndarray, land: np.ndarray) -> None:
    west, south, east, north = region.bounds
    window = np.s_[
        round((region.north - north) * CELL_PIXELS) : round((region.north - south) * CELL_PIXELS) + 1,
        round((west - region.west) * CELL_PIXELS) : round((east - region.west) * CELL_PIXELS) + 1,
    ]
    latitudes = region.north - np.arange(heights.shape[0])[window[0]] / CELL_PIXELS
    longitudes = region.west + np.arange(heights.shape[1])[window[1]] / CELL_PIXELS
    heights, land, gebco = heights[window], land[window], sample_gebco(read_gebco(region), latitudes, longitudes)
    steps, sea_side = [], []
    for first, second in ((np.s_[:, :-1], np.s_[:, 1:]), (np.s_[:-1], np.s_[1:])):
        for shore, water in ((first, second), (second, first)):
            coast = land[shore] & ~land[water]
            steps.append(heights[shore][coast] - gebco[water][coast])
            sea_side.append(gebco[water][coast])
    steps, sea_side = np.concatenate(steps), np.concatenate(sea_side)
    published = steps + sea_side - np.minimum(sea_side, 0)
    print(f"Degrau terra menos mar em {steps.size} pares da costa, GEBCO original (m): {percentiles(steps)}")
    print(f"Degrau terra menos mar, GEBCO limitado a 0 m (publicado) (m): {percentiles(published)}")
    print(f"GEBCO no lado do mar da costa (m): {percentiles(sea_side)}, {np.mean(sea_side > 0):.1%} acima de zero")
    print(f"Mar do Copernicus com GEBCO acima de zero: {np.mean(gebco[~land] > 0):.2%}, máximo {gebco[~land].max():.1f} m")
    print(f"Terra menos GEBCO na terra (m): {percentiles((heights - gebco)[land])}")
    low = land & (heights <= 10)
    print(f"Terra até 10 m: {low.sum() / land.sum():.1%} da terra")
    flat = low[:, :-1] & low[:, 1:]
    rounded = np.rint(heights)
    equal = rounded[:, :-1] == rounded[:, 1:]
    single = np.abs(rounded[:, :-1] - rounded[:, 1:]) == 1
    print(f"Quantização na terra até 10 m: {equal[flat].mean():.1%} dos vizinhos ficam iguais, {single[flat].mean():.1%} viram degrau de 1 m")
    print(f"Terra arredondada para zero ou menos: {np.mean(rounded[land] <= 0):.2%}")


def main() -> None:
    region = selected_region()
    metadata = json.loads((region.output / "metadata.json").read_text())
    published = metadata["min_level"], metadata["max_level"], tuple(metadata["bounds"])
    if published != (MIN_LEVEL, MAX_LEVEL, region.bounds):
        raise SystemExit("metadata.json não confere com a geração.")
    results = [check_level(region, level) for level in range(MIN_LEVEL, MAX_LEVEL + 1)]
    heights, land = read_copernicus(region)
    compare_places(region, heights, land)
    compare_summits(region, heights)
    if not region.inland:
        report_coast(region, heights, land)
    if not all(results):
        raise SystemExit("Verificação com falhas.")
    print("Verificação concluída sem falhas.")


if __name__ == "__main__":
    main()
