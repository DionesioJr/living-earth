# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "shapely>=2.1"]
# ///
import argparse
import json
import math
import zlib
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from itertools import repeat

import numpy as np

from build import BLOCK_TILES, CELLS, HEIGHT_SOURCES, KINDS, OBSTACLE_SAMPLES, TALLEST_TREE_M, UNKNOWN_HEIGHT, WORKERS
from obstacles import obstacle_mask, water_mask
from regions import LEVEL, NDVI_REGIONS, REGIONS, TILE_DEGREES, output_path, source_path, tile_bounds

RAW_BYTES = CELLS * CELLS * 3
TREE_KINDS = (KINDS["tree"], KINDS["mangrove"])
CELL_METRES = TILE_DEGREES * 111_195 / CELLS
SAMPLED_BLOCKS = 12
SHIFT_DEGREES = 0.002
AREAS = {
    "recife": {
        "Mangue do Pina": (-34.8960, -8.0985, 500),
        "Parque dos Manguezais": (-34.9030, -8.1040, 400),
        "Mata de Dois Irmãos": (-34.9500, -8.0060, 500),
        "Olinda (cidade alta)": (-34.8520, -8.0135, 500),
        "Centro (Santo Antônio)": (-34.8790, -8.0645, 500),
        "Mar, 5 km a leste do Pina": (-34.8300, -8.0950, 500),
    },
    "fernando_de_noronha": {
        "Morro do Pico": (-32.4215, -3.8450, 400),
        "Ponta da Sapata": (-32.4650, -3.8720, 400),
        "Pista do aeroporto": (-32.4230, -3.8550, 150),
    },
}


def read(region: str, x: int, y: int) -> np.ndarray:
    path = output_path(region) / str(x) / f"{y}.bin"
    if not path.exists():
        return np.zeros((3, CELLS, CELLS), np.uint8)
    return np.frombuffer(zlib.decompress(path.read_bytes()), np.uint8).reshape(3, CELLS, CELLS)


def check_block(region: str, block: tuple[int, int]) -> Counter:
    x, y = block
    found = Counter()
    size = BLOCK_TILES * CELLS
    kind = np.zeros((size, size), np.uint8)
    for column in range(BLOCK_TILES):
        for row in range(BLOCK_TILES):
            kind[row * CELLS : (row + 1) * CELLS, column * CELLS : (column + 1) * CELLS] = read(
                region, x + column, y + row
            )[0]
    is_tree = np.isin(kind, TREE_KINDS)
    if not is_tree.any():
        return found
    found["árvores conferidas"] = int(is_tree.sum())
    found["árvores sobre água"] = int(
        (is_tree & water_mask(region, x, y, BLOCK_TILES, BLOCK_TILES, CELLS)).sum()
    )
    obstacles = obstacle_mask(region, x, y, BLOCK_TILES, BLOCK_TILES, CELLS * OBSTACLE_SAMPLES)
    rows, columns = np.nonzero(is_tree)
    middle = OBSTACLE_SAMPLES // 2
    found["árvores sobre prédio, rua ou rio"] = int(
        obstacles[rows * OBSTACLE_SAMPLES + middle, columns * OBSTACLE_SAMPLES + middle].sum()
    )
    return found


class Grid:
    def __init__(self, region: str):
        self.region = region
        self.tiles = {}

    def window(self, longitude: float, latitude: float, reach: int) -> np.ndarray:
        column, row = (int(value / TILE_DEGREES * CELLS) for value in (longitude + 180, 90 - latitude))
        columns, rows = (np.arange(center - reach, center + reach + 1) for center in (column, row))
        window = np.empty((3, len(rows), len(columns)), np.uint8)
        for x in np.unique(columns // CELLS).tolist():
            for y in np.unique(rows // CELLS).tolist():
                if (x, y) not in self.tiles:
                    self.tiles[x, y] = read(self.region, x, y)
                inside = np.ix_(rows // CELLS == y, columns // CELLS == x)
                part = np.ix_(rows[rows // CELLS == y] % CELLS, columns[columns // CELLS == x] % CELLS)
                for plane in range(3):
                    window[plane][inside] = self.tiles[x, y][plane][part]
        return window


def describe_area(grid: Grid, longitude: float, latitude: float, radius: float) -> str:
    reach = math.ceil(radius / CELL_METRES)
    kind, height, _ = grid.window(longitude, latitude, reach)
    rows, columns = np.ogrid[-reach : reach + 1, -reach : reach + 1]
    is_near = np.hypot(rows, columns) <= reach
    is_tree = np.isin(kind, TREE_KINDS) & is_near
    known = height[is_tree & (height != UNKNOWN_HEIGHT)]
    text = f"altura mediana {np.median(known):.0f} m, máxima {known.max()} m" if len(known) else "sem altura"
    mangrove = (kind[is_near] == KINDS["mangrove"]).mean()
    return f"{is_tree.sum() / is_near.sum():.0%} com árvore, {mangrove:.0%} mangue, {text}"


def compare_with_mapped_trees(grid: Grid) -> None:
    path = source_path(grid.region, "openstreetmap.json")
    if grid.region in NDVI_REGIONS or not path.exists():
        return
    trees = np.array([(node["lon"], node["lat"]) for node in json.loads(path.read_text())["elements"]])
    if not len(trees):
        return
    shifted = trees + np.random.default_rng(1).uniform(-SHIFT_DEGREES, SHIFT_DEGREES, trees.shape)

    def share(points: np.ndarray) -> float:
        return float(np.mean([np.isin(grid.window(*point, 2)[0], TREE_KINDS).any() for point in points.tolist()]))

    print(
        f"Árvores do OpenStreetMap ({len(trees)}): {share(trees):.0%} com copa a cerca de 10 m; "
        f"os mesmos pontos deslocados ao acaso: {share(shifted):.0%}"
    )


def verify(region: str) -> bool:
    output = output_path(region)
    metadata = json.loads((output / "metadata.json").read_text())
    failures, kinds, sources = Counter(), Counter(), Counter()
    heights = np.zeros(256, np.int64)
    west, south, east, north = REGIONS[region]
    tiles = size = 0
    blocks = Counter()
    for path in output.glob("*/*.bin"):
        content = path.read_bytes()
        size += len(content)
        tiles += 1
        raw = zlib.decompress(content)
        if len(raw) != RAW_BYTES:
            failures["blocos com tamanho errado"] += 1
            continue
        kind, height, source = np.frombuffer(raw, np.uint8).reshape(3, CELLS, CELLS)
        is_tree = np.isin(kind, TREE_KINDS)
        x, y = int(path.parent.name), int(path.stem)
        bounds = tile_bounds(x, y)
        failures["blocos fora da região"] += bounds[2] <= west or bounds[0] >= east or bounds[3] <= south or bounds[1] >= north
        failures["blocos vazios"] += not kind.any()
        failures["árvore sem altura nem aviso"] += int((is_tree & (height == 0)).sum())
        failures["altura fora de árvore"] += int((~is_tree & (height > 0)).sum())
        failures["altura sem origem"] += int((is_tree != (source > 0)).sum())
        is_unknown = source == HEIGHT_SOURCES["unknown"]
        failures["altura desconhecida mal marcada"] += int((is_unknown != (height == UNKNOWN_HEIGHT)).sum())
        failures["altura impossível"] += int(((height > TALLEST_TREE_M) & ~is_unknown).sum())
        for name, value in KINDS.items():
            kinds[name] += int((kind == value).sum())
        for name, value in HEIGHT_SOURCES.items():
            sources[name] += int((source == value).sum())
        heights += np.bincount(height[is_tree], minlength=256)
        blocks[x // BLOCK_TILES * BLOCK_TILES, y // BLOCK_TILES * BLOCK_TILES] += int(is_tree.sum())
    failures["contagem de blocos divergente"] += tiles != metadata["tiles"]
    for name, count in metadata["cells"].items():
        failures["contagem de células divergente"] += count != kinds[name]
    hectares = CELL_METRES**2 * math.cos(math.radians((south + north) / 2)) / 1e4
    print(f"{region}: {tiles} blocos de nível {LEVEL}, {size / 1e6:.2f} MB")
    print("Área em hectares:", {name: round(count * hectares) for name, count in kinds.items() if name != "none"})
    print("Origem da altura:", {name: count for name, count in sources.items() if name != "none"})
    known = heights[:UNKNOWN_HEIGHT].cumsum()
    if known[-1]:
        print("Altura (p5, p50, p95):", [int(np.searchsorted(known, known[-1] * q)) for q in (0.05, 0.5, 0.95)])
    ordered = [block for block, _ in blocks.most_common()]
    sampled = ordered[:: max(1, len(ordered) // SAMPLED_BLOCKS)]
    with ProcessPoolExecutor(WORKERS) as pool:
        checked = sum(pool.map(check_block, repeat(region), sampled), Counter())
    print(f"Sobreposição em {len(sampled)} de {len(ordered)} grupos de blocos: {checked['árvores conferidas']} células")
    for name in ("árvores sobre água", "árvores sobre prédio, rua ou rio"):
        failures[name] += checked[name]
    grid = Grid(region)
    for name, area in AREAS.get(region, {}).items():
        print(f"{name}, raio {area[2]} m: {describe_area(grid, *area)}")
    compare_with_mapped_trees(grid)
    failures = {name: count for name, count in failures.items() if count}
    print(f"Falhas: {failures or 'nenhuma'}", flush=True)
    return not failures


def main() -> None:
    parser = argparse.ArgumentParser(description="Verifica os blocos de vegetação publicados.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    if not verify(parser.parse_args().region):
        raise SystemExit("Verificação com falhas.")


if __name__ == "__main__":
    main()
