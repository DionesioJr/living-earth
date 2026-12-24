# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4"]
# ///
import argparse
import json
import os
import time
import zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import rasterio

from gebco import GebcoArchive

TILE_CELLS = 256
TILE_SAMPLES = TILE_CELLS + 1
STRIP_ROWS = 256
BLOCK_ROWS = 32
PREVIEW_MAX_LEVEL = 4
THREADS = os.cpu_count() or 4
WRITER_THREADS = 32
METADATA = {
    "source": "GEBCO_2026 Grid (ice surface elevation, 15 arc-second)",
    "attribution": "GEBCO Compilation Group (2026) GEBCO 2026 Grid (doi: 10.5285/4f68d5c7-45eb-f999-e063-7086abc036fa)",
}


def log(message: str) -> None:
    print(f"[{time.strftime('%H:%M:%S')}] {message}", flush=True)


def triangle_taps(node_count: int, cells_per_node: float) -> tuple[np.ndarray, np.ndarray]:
    support = max(1.0, cells_per_node)
    centers = np.arange(node_count) * cells_per_node - 0.5
    first = np.ceil(centers - support).astype(np.int64)
    indices = first[:, None] + np.arange(int(2 * support) + 1)
    weights = np.clip(1 - np.abs(indices - centers[:, None]) / support, 0, None)
    return indices, (weights / weights.sum(axis=1, keepdims=True)).astype(np.float32)


def build_base(source: GebcoArchive, level: int, pool: ThreadPoolExecutor) -> np.ndarray:
    rows = TILE_CELLS * 2**level + 1
    columns = TILE_CELLS * 2 ** (level + 1)
    row_indices, row_weights = triangle_taps(rows, source.height / (rows - 1))
    column_indices, column_weights = triangle_taps(columns, source.width / columns)
    column_indices %= source.width
    grid = np.empty((rows, columns), np.int16)

    for start in range(1, rows - 1, STRIP_ROWS):
        end = min(start + STRIP_ROWS, rows - 1)
        first_row = max(0, row_indices[start, 0])
        strip = source.read(first_row, min(source.height, row_indices[end - 1, -1] + 1))

        def resample(block_start: int) -> None:
            rows_slice = slice(block_start, min(block_start + BLOCK_ROWS, end))
            vertical = sum(
                row_weights[rows_slice, tap, None] * strip[np.clip(row_indices[rows_slice, tap] - first_row, 0, len(strip) - 1)]
                for tap in range(row_indices.shape[1])
            )
            grid[rows_slice] = np.rint(
                sum(vertical[:, column_indices[:, tap]] * column_weights[:, tap] for tap in range(column_indices.shape[1]))
            )

        list(pool.map(resample, range(start, end, BLOCK_ROWS)))
        if (start // STRIP_ROWS) % 16 == 0:
            log(f"Reamostragem do nível {level}: {end / rows:.0%}")

    grid[0] = np.rint(source.read(0, 1).mean())
    grid[-1] = np.rint(source.read(source.height - 1, source.height).mean())
    return grid


def coarsen(fine: np.ndarray, pool: ThreadPoolExecutor) -> np.ndarray:
    rows = (fine.shape[0] - 1) // 2 + 1
    coarse = np.empty((rows, fine.shape[1] // 2), np.int16)

    def smooth(start: int) -> None:
        end = min(start + BLOCK_ROWS, rows - 1)
        window = fine[2 * start - 1 : 2 * end].astype(np.int32)
        vertical = window[:-2:2] + 2 * window[1:-1:2] + window[2::2]
        east = vertical[:, 1::2]
        coarse[start:end] = np.rint((np.roll(east, 1, axis=1) + 2 * vertical[:, ::2] + east) / 16)

    list(pool.map(smooth, range(1, rows - 1, BLOCK_ROWS)))
    coarse[0] = np.rint((fine[0].mean() + fine[1].mean()) / 2)
    coarse[-1] = np.rint((fine[-1].mean() + fine[-2].mean()) / 2)
    return coarse


def write_atomically(path: Path, content: bytes) -> None:
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_bytes(content)
    temporary.replace(path)


def publish_level(grid: np.ndarray, level: int, output: Path, pool: ThreadPoolExecutor) -> None:
    def publish_column(x: int) -> int:
        directory = output / str(level) / str(x)
        directory.mkdir(parents=True, exist_ok=True)
        columns = np.arange(x * TILE_CELLS, x * TILE_CELLS + TILE_SAMPLES) % grid.shape[1]
        strip = grid[:, columns].astype("<i2")
        size = 0
        for y in range(2**level):
            content = zlib.compress(strip[y * TILE_CELLS : y * TILE_CELLS + TILE_SAMPLES].tobytes(), 6)
            write_atomically(directory / f"{y}.bin", content)
            size += len(content)
        return size

    size = sum(pool.map(publish_column, range(2 ** (level + 1))))
    log(f"Nível {level} publicado: {2 ** (2 * level + 1)} blocos, {size / 1e6:.1f} MB")


def publish_metadata(output: Path, max_level: int) -> None:
    metadata = METADATA | {
        "min_level": 0,
        "max_level": max_level,
        "tile_samples": TILE_SAMPLES,
        "encoding": "zlib-i16le",
    }
    write_atomically(output / "metadata.json", (json.dumps(metadata, indent=2) + "\n").encode())
    log(f"metadata.json publicado com max_level {max_level}")


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera os blocos de relevo a partir do GEBCO_2026.")
    parser.add_argument("--archive", type=Path, default=Path.home() / "earth-terrain-work/gebco_2026_geotiff.zip")
    parser.add_argument("--output", type=Path, default=Path(__file__).resolve().parents[2] / "data/terrain")
    parser.add_argument("--max-level", type=int, choices=range(8), default=7)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)

    with rasterio.Env(GDAL_CACHEMAX=512), ThreadPoolExecutor(THREADS) as pool:
        source = GebcoArchive(options.archive)
        log(f"Fonte: {source.width} x {source.height}")
        grids = {options.max_level: build_base(source, options.max_level, pool)}
        for level in range(options.max_level - 1, -1, -1):
            grids[level] = coarsen(grids[level + 1], pool)
    log("Pirâmide calculada")

    with ThreadPoolExecutor(WRITER_THREADS) as pool:
        preview = min(PREVIEW_MAX_LEVEL, options.max_level)
        for level in range(preview + 1):
            publish_level(grids.pop(level), level, options.output, pool)
        publish_metadata(options.output, preview)
        for level in range(preview + 1, options.max_level + 1):
            publish_level(grids.pop(level), level, options.output, pool)
        if options.max_level > preview:
            publish_metadata(options.output, options.max_level)
    log("Concluído")


if __name__ == "__main__":
    main()
