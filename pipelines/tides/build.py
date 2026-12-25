# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "scipy>=1.13"]
# ///
import argparse
import json
import shutil
import zlib
from datetime import datetime, timezone
from pathlib import Path

import numpy as np
from scipy.spatial import cKDTree

from sources import CELLS_PER_DEGREE, COLUMNS, CONSTITUENTS, EXCLUDED, METADATA, OUTPUT, PRODUCT_TIME, ROWS, SOURCE

TILE_CELLS = 80
TILE_SAMPLES = TILE_CELLS + 1
TILE_COLUMNS, TILE_ROWS = COLUMNS // TILE_CELLS, (ROWS - 1) // TILE_CELLS
SCALE_M = 0.001
CENTIMETRES_PER_UNIT = SCALE_M * 100
COASTAL_FILL_KM = 50
ABSENT = 255
EARTH_RADIUS_KM = 6371.0
MINOR_TO_MAJOR = {"P1": ("K1", 0.331), "K2": ("S2", 0.272)}
RATIO_TOLERANCE_CM, RATIO_TOLERANCE = 15, 0.15


def unit_vectors(rows: np.ndarray, columns: np.ndarray) -> np.ndarray:
    latitudes = np.radians(90 - rows / CELLS_PER_DEGREE)
    longitudes = np.radians(columns / CELLS_PER_DEGREE - 180)
    return np.stack(
        [np.cos(latitudes) * np.cos(longitudes), np.cos(latitudes) * np.sin(longitudes), np.sin(latitudes)], axis=1
    )


def load(name: str) -> np.ndarray:
    values = np.load(SOURCE / f"{name}.npy")
    if values.shape != (2, ROWS, COLUMNS):
        raise SystemExit(f"Formato inesperado em {name}: {values.shape}")
    return np.roll(values[:, ::-1], COLUMNS // 2, axis=2)


def implausible() -> np.ndarray:
    rejected = np.zeros((ROWS, COLUMNS), bool)
    for minor, (major, ratio) in MINOR_TO_MAJOR.items():
        smaller, larger = load(minor), load(major)
        difference = np.hypot(*(smaller - ratio * larger))
        rejected |= difference > RATIO_TOLERANCE_CM + RATIO_TOLERANCE * np.hypot(*larger)
    return rejected


def nearest_sources(modelled: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    sea, empty = np.nonzero(modelled), np.nonzero(~modelled)
    chords, nearest = cKDTree(unit_vectors(*sea)).query(
        unit_vectors(*empty),
        distance_upper_bound=2 * np.sin(COASTAL_FILL_KM / EARTH_RADIUS_KM / 2),
        workers=2,
    )
    reached = np.isfinite(chords)
    distance = np.full(modelled.shape, ABSENT, np.uint8)
    distance[modelled] = 0
    kilometres = 2 * EARTH_RADIUS_KM * np.arcsin(chords[reached] / 2)
    empty = tuple(index[reached] for index in empty)
    distance[empty] = np.ceil(kilometres).astype(np.uint8)
    sources = np.arange(modelled.size).reshape(modelled.shape)
    sources[empty] = np.ravel_multi_index(tuple(index[nearest[reached]] for index in sea), modelled.shape)
    return distance, sources


def quantize(name: str, values: np.ndarray, distance: np.ndarray, sources: np.ndarray) -> np.ndarray:
    stored = np.rint(values.reshape(2, -1)[:, sources] / CENTIMETRES_PER_UNIT)
    stored[:, distance == ABSENT] = 0
    if np.isnan(stored).any() or np.abs(stored).max() > 32767:
        raise SystemExit(f"{name} não cabe em 16 bits ou tem falhas na área modelada")
    return stored.astype(np.int16)


def tile(planes: np.ndarray, column: int, row: int) -> np.ndarray:
    rows = np.arange(row * TILE_CELLS, row * TILE_CELLS + TILE_SAMPLES)
    columns = np.arange(column * TILE_CELLS, column * TILE_CELLS + TILE_SAMPLES) % COLUMNS
    return planes[..., rows[:, None], columns]


def encode(distance: np.ndarray, planes: np.ndarray) -> bytes:
    flat = planes.reshape(-1, TILE_SAMPLES**2)
    differences = np.diff(flat, axis=1, prepend=np.int16(0)).astype("<i2")
    return zlib.compress(distance.tobytes() + differences.tobytes(), 9)


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera o atlas de marés do planeta a partir do EOT20.")
    parser.add_argument("--output", type=Path, default=OUTPUT)
    options = parser.parse_args()
    temporary = options.output.with_name(options.output.name + ".tmp")
    if temporary.exists():
        shutil.rmtree(temporary)

    rejected = implausible()
    modelled = ~rejected
    for name in CONSTITUENTS:
        modelled &= ~np.isnan(load(name)).any(axis=0)
    distance, sources = nearest_sources(modelled)
    planes = np.empty((len(CONSTITUENTS), 2, ROWS, COLUMNS), np.int16)
    for index, name in enumerate(CONSTITUENTS):
        planes[index] = quantize(name, load(name), distance, sources)
        print(f"{name}: componente máxima {np.abs(planes[index]).max() * SCALE_M:.3f} m", flush=True)

    count = size = 0
    for column in range(TILE_COLUMNS):
        folder = temporary / str(column)
        folder.mkdir(parents=True)
        for row in range(TILE_ROWS):
            coverage = tile(distance, column, row)
            if (coverage == ABSENT).all():
                continue
            content = encode(coverage, tile(planes, column, row))
            (folder / f"{row}.bin").write_bytes(content)
            count, size = count + 1, size + len(content)

    metadata = METADATA | {
        "data_timestamp": PRODUCT_TIME,
        "created_time": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "constituents": list(CONSTITUENTS),
        "excluded_constituents": EXCLUDED,
        "rejected_cells": int(rejected.sum()),
        "rejection_rule": "P1/K1 or K2/S2 far from the ratio of the tidal potential, artefacts of river cells",
        "components": "A*cos(G) and A*sin(G), A amplitude, G Greenwich phase lag",
        "reference_level": "mean sea level, not chart datum",
        "scale_m": SCALE_M,
        "cells_per_degree": CELLS_PER_DEGREE,
        "tile_cells": TILE_CELLS,
        "encoding": "zlib(u8 distance_km, delta-i16le components)",
        "absent_distance": ABSENT,
        "coastal_fill_km": COASTAL_FILL_KM,
        "coastal_fill": "cells without model within coastal_fill_km repeat the nearest modelled cell; distance_km is 0 where the model has its own value",
    }
    (temporary / "metadata.json").write_text(json.dumps(metadata, indent=2) + "\n")
    previous = options.output.with_name(options.output.name + ".old")
    if options.output.exists():
        options.output.rename(previous)
    temporary.rename(options.output)
    if previous.exists():
        shutil.rmtree(previous)
    print(f"Publicado em {options.output}: {count} blocos, {size / 1e6:.1f} MB, {modelled.mean():.1%} das células com modelo, {rejected.sum()} rejeitadas")


if __name__ == "__main__":
    main()
