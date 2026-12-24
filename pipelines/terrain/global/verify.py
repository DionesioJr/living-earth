# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4"]
# ///
import argparse
import json
import math
import os
import zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

from gebco import GebcoArchive

PLACES = {
    "Everest": (27.988, 86.925),
    "Challenger Deep": (11.35, 142.2),
    "Recife": (-8.05, -34.9),
    "Mar Morto": (31.5, 35.5),
}
SEARCH_DEGREES = 0.1


def read_tile(root: Path, level: int, x: int, y: int) -> np.ndarray:
    content = zlib.decompress((root / str(level) / str(x) / f"{y}.bin").read_bytes())
    return np.frombuffer(content, "<i2").reshape(257, 257)


def check_level(root: Path, level: int, pool: ThreadPoolExecutor) -> bool:
    columns, rows = 2 ** (level + 1), 2**level
    expected = {f"{x}/{y}.bin" for x in range(columns) for y in range(rows)}
    present = {
        f"{directory.name}/{entry.name}" for directory in os.scandir(root / str(level)) for entry in os.scandir(directory)
    }
    if present != expected:
        print(f"Nível {level}: FALHA, {len(present)} arquivos, esperados {len(expected)}", flush=True)
        return False

    west, east, north, south = (np.empty((columns, rows, 257), np.int16) for _ in range(4))
    lowest, highest = np.empty((columns, rows), np.int16), np.empty((columns, rows), np.int16)

    def load_column(x: int) -> None:
        for y in range(rows):
            tile = read_tile(root, level, x, y)
            west[x, y], east[x, y], north[x, y], south[x, y] = tile[:, 0], tile[:, -1], tile[0], tile[-1]
            lowest[x, y], highest[x, y] = tile.min(), tile.max()

    list(pool.map(load_column, range(columns)))
    failures = {
        "leste/oeste": int((east[:-1] != west[1:]).any(axis=2).sum()),
        "antimeridiano": int((east[-1] != west[0]).any(axis=1).sum()),
        "norte/sul": int((south[:, :-1] != north[:, 1:]).any(axis=2).sum()),
        "polos": int(np.ptp(north[:, 0]) != 0) + int(np.ptp(south[:, -1]) != 0),
    }
    print(
        f"Nível {level}: {len(present)} blocos, bordas divergentes {failures}, "
        f"polo norte {north[0, 0, 0]} m, polo sul {south[0, -1, 0]} m, "
        f"mínimo {lowest.min()} m, máximo {highest.max()} m",
        flush=True,
    )
    return not any(failures.values())


def bilinear(values: np.ndarray, row: float, column: float) -> float:
    top, left = math.floor(row), math.floor(column)
    down, right = row - top, column - left
    corner = values[top : top + 2, left : left + 2].astype(float)
    return float(np.array([1 - down, down]) @ corner @ np.array([1 - right, right]))


def compare_places(root: Path, level: int, source: GebcoArchive) -> None:
    span = 180 / 2**level
    cell = 180 / source.height
    reach = round(SEARCH_DEGREES / cell)
    node_reach = round(SEARCH_DEGREES * 256 / span)
    for name, (latitude, longitude) in PLACES.items():
        row, column = (90 - latitude) / cell, (longitude + 180) / cell
        top, left = int(row) - reach, int(column) - reach
        window = source.read(top, top + 2 * reach + 1, left, left + 2 * reach + 1)
        source_cell = int(window[reach, reach])
        source_point = bilinear(window, row - 0.5 - top, column - 0.5 - left)

        node_row, node_column = (90 - latitude) / span * 256, (longitude + 180) / span * 256
        x, y = int(node_column // 256), int(node_row // 256)
        mosaic = np.empty((769, 769), np.int16)
        for dx in range(3):
            for dy in range(3):
                mosaic[dy * 256 : dy * 256 + 257, dx * 256 : dx * 256 + 257] = read_tile(root, level, x + dx - 1, y + dy - 1)
        local_row, local_column = node_row - (y - 1) * 256, node_column - (x - 1) * 256
        tile_point = bilinear(mosaic, local_row, local_column)
        middle_row, middle_column = round(local_row), round(local_column)
        nearby = mosaic[
            middle_row - node_reach : middle_row + node_reach + 1, middle_column - node_reach : middle_column + node_reach + 1
        ]
        print(
            f"{name}: célula GEBCO {source_cell} m, GEBCO interpolado {source_point:.1f} m, "
            f"nível {level} {tile_point:.1f} m, diferença para a célula {tile_point - source_cell:+.1f} m, "
            f"para o interpolado {tile_point - source_point:+.1f} m | em {SEARCH_DEGREES} grau: "
            f"GEBCO {window.min()} a {window.max()} m, nível {level} {nearby.min()} a {nearby.max()} m",
            flush=True,
        )


def main() -> None:
    parser = argparse.ArgumentParser(description="Verifica os blocos de relevo publicados.")
    parser.add_argument("--archive", type=Path, default=Path.home() / "earth-terrain-work/gebco_2026_geotiff.zip")
    parser.add_argument("--output", type=Path, default=Path(__file__).resolve().parents[3] / "data/terrain")
    parser.add_argument("--levels", type=int, nargs="*")
    parser.add_argument("--places", action="store_true")
    options = parser.parse_args()
    max_level = json.loads((options.output / "metadata.json").read_text())["max_level"]
    levels = range(max_level + 1) if options.levels is None else options.levels

    with ThreadPoolExecutor(os.cpu_count()) as pool:
        results = [check_level(options.output, level, pool) for level in levels]
    if options.places:
        compare_places(options.output, max_level, GebcoArchive(options.archive))
    if not all(results):
        raise SystemExit("Verificação com falhas.")
    print("Verificação concluída sem falhas.")


if __name__ == "__main__":
    main()
