# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4"]
# ///
import argparse
import json
import zlib
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import rasterio

from build import CLASSES, GLOBAL_LEVELS, GLOBAL_OUTPUT
from paths import CLASSIFIED, COPERNICUS, DATA
from sources import (
    GEBCO_ROWS, LAND, OCEAN, TILE_CELLS, WBM_PIXELS, WORKERS,
    Source, cell_name, classified_source, copernicus_source, region_heights, region_names, region_terrain, shoreline_path,
    shoreline_source,
)

SAMPLES = TILE_CELLS + 1
NAMES = {0: "terra", 1: "oceano", 2: "lago", 3: "rio", 255: "desconhecido"}
RANDOM_NODES = 60
GLOBAL_PLACES = {
    "Pacífico central": (0, -160),
    "Brasil central": (-12, -52),
    "Mar Morto": (31.5, 35.5),
    "Mar Cáspio": (40, 51),
    "Mar Negro": (43, 34),
    "Lago Superior": (47.7, -87.5),
    "Lago Vitória": (-1, 33),
    "Depressão de Qattara": (29.8, 27.5),
    "Lago Eyre": (-28.5, 137.3),
    "Groenlândia, interior": (72, -40),
    "Antártida, interior": (-78, 106),
    "Plataforma de Ross": (-81, -175),
    "Recife, terra": (-8.05, -34.95),
    "Recife, alto-mar": (-8.1, -34.75),
}
REGION_PLACES = {
    "recife": {
        "Marco Zero": (-8.0631, -34.8711),
        "Porto do Recife, bacia": (-8.0560, -34.8680),
        "Alto da Sé": (-8.0135, -34.8506),
        "Alto-mar": (-8.1, -34.75),
    },
    "fernando_de_noronha": {
        "Morro do Pico": (-3.8456, -32.4242),
        "Aeroporto": (-3.8549, -32.4233),
        "Alto-mar": (-3.70, -32.60),
    },
}


def tile_path(root: Path, level: int, x: int, y: int) -> Path:
    return root / str(level) / str(x) / f"{y}.bin"


def read_tile(root: Path, level: int, x: int, y: int) -> np.ndarray:
    content = zlib.decompress(tile_path(root, level, x, y).read_bytes())
    return np.frombuffer(content, np.uint8).reshape(SAMPLES, SAMPLES)


def node_value(root: Path, level: int, row: int, column: int) -> int:
    x, y = min(column // TILE_CELLS, 2 ** (level + 1) - 1), min(row // TILE_CELLS, 2**level - 1)
    return int(read_tile(root, level, x, y)[row - y * TILE_CELLS, column - x * TILE_CELLS])


def check_level(root: Path, level: int, expected: set[tuple[int, int]], wraps: bool) -> bool:
    files = [path for path in (root / str(level)).glob("*/*")]
    present = {(int(path.parent.name), int(path.stem)) for path in files if path.suffix == ".bin"}
    if present != expected or len(files) != len(expected):
        print(f"Nível {level}: FALHA, {len(files)} arquivos, esperados {len(expected)}", flush=True)
        return False

    def load(tile: tuple[int, int]) -> tuple:
        samples = read_tile(root, level, *tile)
        edges = samples[:, 0].copy(), samples[:, -1].copy(), samples[0].copy(), samples[-1].copy()
        return tile, edges, np.bincount(samples[:-1, :-1].ravel(), minlength=256)

    counts, edges = np.zeros(256, np.int64), {}
    with ThreadPoolExecutor(WORKERS) as pool:
        for tile, tile_edges, tile_counts in pool.map(load, sorted(expected)):
            edges[tile] = tile_edges
            counts += tile_counts
    pairs = divergent = 0
    columns = 2 ** (level + 1)
    for (x, y), (_, east, _, south) in edges.items():
        right = ((x + 1) % columns if wraps else x + 1, y)
        for edge, neighbour, side in ((east, right, 0), (south, (x, y + 1), 2)):
            if neighbour in edges:
                pairs += 1
                divergent += not np.array_equal(edge, edges[neighbour][side])
    poles = 0
    if wraps:
        north = np.concatenate([edges[x, 0][2] for x in range(columns)])
        south = np.concatenate([edges[x, 2**level - 1][3] for x in range(columns)])
        poles = int(np.ptp(north) != 0) + int(np.ptp(south) != 0)
    unexpected = [value for value in np.flatnonzero(counts) if value not in CLASSES.values()]
    shares = ", ".join(f"{NAMES[v]} {counts[v] / counts.sum():.3%}" for v in NAMES if counts[v])
    print(
        f"Nível {level}: {len(expected)} blocos, {pairs} bordas, {divergent} divergentes, "
        f"polos irregulares {poles}, classes inesperadas {unexpected} | {shares}",
        flush=True,
    )
    return not divergent and not poles and not unexpected


def counted_class(source: Source, level: int, row: int, column: int, height: int | None) -> dict[int, float]:
    spacing = source.spacing(level)
    top, left = (row - 0.5) * spacing + source.row_offset, (column - 0.5) * spacing + source.column_offset
    bottom, right = top + spacing, left + spacing
    if height is not None:
        top, bottom = max(top, 0), min(bottom, height)
    first_row, end_row = int(np.floor(top)), int(np.ceil(bottom))
    first_column, end_column = int(np.floor(left)), int(np.ceil(right))
    pixels = source.read(first_row, end_row, first_column, end_column)
    rows, columns = np.arange(first_row, end_row), np.arange(first_column, end_column)
    row_weights = np.minimum(rows + 1, bottom) - np.maximum(rows, top)
    column_weights = np.minimum(columns + 1, right) - np.maximum(columns, left)
    weights = np.outer(row_weights, column_weights)
    return {int(value): float(weights[pixels == value].sum()) for value in np.unique(pixels)}


def dominant(source: Source, level: int, row: int, column: int, height: int | None, value: int) -> bool:
    areas = counted_class(source, level, row, column, height)
    return areas.get(value, 0) >= max(areas.values()) - 1e-9


def check_random_nodes(
    root: Path, source: Source, tiles: dict[int, list[tuple[int, int]]], height: int | None, kept_original: Callable | None = None
) -> bool:
    generator = np.random.default_rng(2026)
    checked = mixed = wrong = 0
    for level, group in tiles.items():
        for _ in range(RANDOM_NODES):
            for attempt in range(20):
                x, y = group[generator.integers(len(group))]
                samples = read_tile(root, level, x, y)
                if np.ptp(samples):
                    break
            changes = np.argwhere(samples[:, 1:] != samples[:, :-1])
            if len(changes) and generator.random() < 0.8:
                row, column = changes[generator.integers(len(changes))]
            else:
                row, column = generator.integers(SAMPLES, size=2)
            node = y * TILE_CELLS + int(row), x * TILE_CELLS + int(column)
            value = int(samples[row, column])
            checked += 1
            mixed += len(counted_class(source, level, *node, height)) > 1
            if not dominant(source, level, *node, height, value):
                wrong += not (kept_original and kept_original(level, x, y, int(row), int(column), value))
    print(f"Classe mais frequente recontada na fonte: {checked} nós, {mixed} com mistura, {wrong} errados", flush=True)
    return wrong == 0


def report_places(root: Path, levels: list[int], source: Source, places: dict[str, tuple[float, float]]) -> None:
    for name, (latitude, longitude) in places.items():
        published = []
        for level in levels:
            nodes = TILE_CELLS * 2**level / 180
            published.append(NAMES[node_value(root, level, round((90 - latitude) * nodes), round((longitude + 180) * nodes))])
        row = int(np.floor((90 - latitude) * source.pixels_per_degree + source.row_offset))
        column = int(np.floor((longitude + 180) * source.pixels_per_degree + source.column_offset))
        value = int(source.read(row, row + 1, column, column + 1)[0, 0])
        print(f"{name}: fonte {NAMES[value]} | níveis {levels[0]} a {levels[-1]}: {', '.join(published)}", flush=True)


def check_low_land(name: str, root: Path, tiles: dict[int, list[tuple[int, int]]], sand_is_land: bool) -> bool:
    level = max(tiles)
    below = below_not_ocean = 0
    lowest = []
    for x, y in tiles[level]:
        content = zlib.decompress(tile_path(DATA / "regions" / name / "terrain", level, x, y).read_bytes())
        heights = np.frombuffer(content, "<i2").reshape(SAMPLES, SAMPLES)[:-1, :-1]
        classes = read_tile(root, level, x, y)[:-1, :-1]
        below += int((heights < 0).sum())
        low = (heights < 0) & (classes == LAND)
        below_not_ocean += int(low.sum())
        if low.any():
            row, column = np.unravel_index(np.where(low, heights, 0).argmin(), heights.shape)
            size = 180 / 2**level
            latitude = 90 - (y + row / TILE_CELLS) * size
            longitude = (x + column / TILE_CELLS) * size - 180
            lowest.append((int(heights[row, column]), latitude, longitude))
    print(f"Nível {level}: {below} nós abaixo de zero no relevo, {below_not_ocean} deles são terra na máscara")
    correct = True
    for height, latitude, longitude in sorted(lowest)[:6]:
        south, west = int(np.floor(latitude)), int(np.floor(longitude))
        with rasterio.open(COPERNICUS / f"{cell_name(south, west)}_WBM.tif") as dataset:
            row, column = round((south + 1 - latitude) * WBM_PIXELS), round((longitude - west) * WBM_PIXELS)
            value = int(dataset.read(1)[min(row, WBM_PIXELS - 1), min(column, WBM_PIXELS - 1)])
        correct &= value == LAND or (sand_is_land and value == OCEAN)
        print(f"  {height} m em {latitude:.4f}, {longitude:.4f}: máscara terra, WBM {NAMES[value]}", flush=True)
    return correct


def check_absent_cells(absent: list[tuple[int, int]]) -> bool:
    gebco = classified_source()
    correct = True
    for south, west in absent:
        pixels = gebco.read((89 - south) * 240, (90 - south) * 240, (west + 180) * 240, (west + 181) * 240)
        land = int((pixels != OCEAN).sum())
        correct &= land == 0
        print(f"{cell_name(south, west)} ausente: {land} de {pixels.size} células do GEBCO não são oceano", flush=True)
    return correct


def verify_global(levels: list[int], samples_source: bool) -> bool:
    results = []
    for level in levels:
        expected = {(x, y) for x in range(2 ** (level + 1)) for y in range(2**level)}
        results.append(check_level(GLOBAL_OUTPUT, level, expected, True))
    if samples_source:
        source = classified_source()
        tiles = {
            level: [(x, y) for x in range(2 ** (level + 1)) for y in range(2**level)] for level in levels
        }
        results.append(check_random_nodes(GLOBAL_OUTPUT, source, tiles, GEBCO_ROWS))
        report_places(GLOBAL_OUTPUT, levels, source, GLOBAL_PLACES)
    return all(results)


def verify_region(name: str, regions: Path) -> bool:
    print(f"Região {name}", flush=True)
    root = regions / name / "water"
    metadata = json.loads((root / "metadata.json").read_text())
    terrain, tiles = region_terrain(name)
    results = [all(metadata[key] == terrain[key] for key in ("min_level", "max_level", "bounds", "tile_samples"))]
    results += [check_level(root, level, set(group), False) for level, group in tiles.items()]
    original, absent = copernicus_source(tiles)
    source = shoreline_source(name, original) if shoreline_path(name).exists() else original

    def kept_original(level: int, x: int, y: int, row: int, column: int, value: int) -> bool:
        node = y * TILE_CELLS + row, x * TILE_CELLS + column
        areas = counted_class(source, level, *node, None)
        touches_inland = value not in (LAND, OCEAN) or max(areas, key=areas.get) not in (LAND, OCEAN)
        submerged = value == OCEAN and region_heights(name, level, x, y)[row, column] < 0
        return bool(touches_inland or submerged) and dominant(original, level, *node, None, value)

    results.append(check_random_nodes(root, source, tiles, None, kept_original))
    report_places(root, sorted(tiles), source, REGION_PLACES.get(name, {}))
    results.append(check_low_land(name, root, tiles, metadata.get("sand_over_sea_floor") == "land"))
    if CLASSIFIED.exists():
        results.append(check_absent_cells(absent))
    return all(results)


def main() -> None:
    parser = argparse.ArgumentParser(description="Verifica as máscaras de água publicadas.")
    parser.add_argument("targets", nargs="*", help="global ou nome da região; vazio verifica tudo")
    parser.add_argument("--levels", type=int, nargs="*", default=list(GLOBAL_LEVELS), help="níveis globais")
    parser.add_argument("--regions-output", type=Path, default=DATA / "regions", help="pasta das regiões verificadas")
    parser.add_argument("--skip-source", action="store_true", help="não compara o global com a fonte")
    options = parser.parse_args()
    with rasterio.Env(GDAL_CACHEMAX=128):
        results = [
            verify_global(options.levels, not options.skip_source) if target == "global" else verify_region(target, options.regions_output)
            for target in options.targets or ["global", *region_names()]
        ]
    if not all(results):
        raise SystemExit("Verificação com falhas.")
    print("Verificação concluída sem falhas.")


if __name__ == "__main__":
    main()
