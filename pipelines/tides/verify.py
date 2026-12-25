# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "pyTMD>=3.1"]
# ///
import argparse
import csv
import io
import json
import urllib.request
import zlib
from datetime import datetime
from pathlib import Path

import numpy as np
from pyTMD.constituents import arguments

from sources import COLUMNS, CONSTITUENTS, OUTPUT, ROWS, SOURCE

ERDDAP = "https://uhslc.soest.hawaii.edu/erddap/tabledap/global_hourly_rqds.csv"
NOAA = "https://api.tidesandcurrents.noaa.gov/mdapi/prod/webapi/stations"
MODIFIED_JULIAN_1970 = 40587
SEPARATED = [name.lower() for name in CONSTITUENTS] + ["s1", "sa", "mu2", "nu2", "l2", "lambda2"]
COMPARED = ("M2", "S2", "N2", "K2", "K1", "O1", "P1", "Q1")
MAXIMUM_RSS_M = 0.10
MAXIMUM_RSS_INSIDE_BAY_M = {"Salvador": 0.15}
SAMPLED_CELLS = 200
RECIFE_CLOCK_ERROR_HOURS = 12
UHSLC_GAUGES = {
    "Recife": (712, "1964-01-01", "1968-01-01", RECIFE_CLOCK_ERROR_HOURS),
    "Suape": (710, "1982-01-01", "1984-02-02", 0),
    "Fernando de Noronha": (203, "1984-04-17", "1987-01-01", 0),
    "Fortaleza": (283, "2016-01-01", "2019-01-01", 0),
    "Salvador": (708, "2015-01-01", "2018-01-01", 0),
}
NOAA_GAUGES = {"Honolulu": 1612340, "Boston": 8443970, "San Francisco": 9414290}
PLAUSIBLE_M = {"M2": (4, 6), "S2": (1.5, 2.5), "K1": (2, 3.5), "O1": (1, 2)}


class Atlas:
    def __init__(self, root: Path):
        self.root = root
        self.metadata = json.loads((root / "metadata.json").read_text())
        self.samples = self.metadata["tile_cells"] + 1

    def tile(self, column: int, row: int) -> tuple[np.ndarray, np.ndarray]:
        raw = zlib.decompress((self.root / f"{column}/{row}.bin").read_bytes())
        count = self.samples**2
        distance = np.frombuffer(raw, np.uint8, count).reshape(self.samples, self.samples)
        differences = np.frombuffer(raw, "<i2", offset=count).reshape(-1, count)
        components = np.cumsum(differences, axis=1, dtype=np.int16)
        return distance, components.reshape(len(CONSTITUENTS), 2, self.samples, self.samples)

    def constants(self, latitude: float, longitude: float) -> tuple[dict[str, complex], float]:
        cells, per_degree = self.metadata["tile_cells"], self.metadata["cells_per_degree"]
        row, column = (90 - latitude) * per_degree, ((longitude + 180) % 360) * per_degree
        top, left = int(row), int(column)
        distance, components = self.tile(left // cells, top // cells)
        window = np.s_[top % cells : top % cells + 2, left % cells : left % cells + 2]
        weights = np.outer((1 - row + top, row - top), (1 - column + left, column - left))
        weights = weights * (distance[window] != self.metadata["absent_distance"])
        weights /= weights.sum()
        parts = (components[(..., *window)] * weights).sum(axis=(2, 3)) * self.metadata["scale_m"]
        return dict(zip(CONSTITUENTS, parts[:, 0] + 1j * parts[:, 1])), float((distance[window] * weights).sum())


def check_tiles(atlas: Atlas) -> bool:
    paths = sorted(atlas.root.glob("*/*.bin"))
    highest = np.zeros(len(CONSTITUENTS))
    edges = {}
    aligned = True
    for path in paths:
        column, row = int(path.parent.name), int(path.stem)
        distance, components = atlas.tile(column, row)
        amplitude = np.hypot(components[:, 0].astype(float), components[:, 1]) * atlas.metadata["scale_m"]
        highest = np.maximum(highest, amplitude.max(axis=(1, 2)))
        edges[column, row] = distance[:, 0], distance[:, -1], components[..., 0], components[..., -1]
    for (column, row), (_, distance, _, components) in edges.items():
        neighbour = edges.get(((column + 1) % 36, row))
        if neighbour:
            aligned &= bool((distance == neighbour[0]).all() and (components == neighbour[2]).all())
    amplitudes = dict(zip(CONSTITUENTS, highest))
    plausible = all(low <= amplitudes[name] <= high for name, (low, high) in PLAUSIBLE_M.items())
    print(f"{'ok   ' if aligned else 'FALHA'} {len(paths)} blocos, bordas iguais às dos vizinhos")
    listing = ", ".join(f"{name} {value:.2f}" for name, value in amplitudes.items())
    print(f"{'ok   ' if plausible else 'FALHA'} amplitude máxima em metros: {listing}")
    return aligned and plausible


def check_source(atlas: Atlas) -> bool:
    if not all((SOURCE / f"{name}.npy").exists() for name in CONSTITUENTS):
        print("Arquivo original ausente, comparação célula a célula não feita.")
        return True
    generator = np.random.default_rng(20)
    rows, columns = generator.integers(1, ROWS - 1, SAMPLED_CELLS), generator.integers(0, COLUMNS, SAMPLED_CELLS)
    originals = np.array([np.load(SOURCE / f"{name}.npy")[:, rows, columns] for name in CONSTITUENTS]) / 100
    worst, checked = 0.0, 0
    for index in np.nonzero(~np.isnan(originals).any(axis=(0, 1)))[0]:
        original = originals[:, 0, index] + 1j * originals[:, 1, index]
        published, distance = atlas.constants(-90 + rows[index] / 8, columns[index] / 8)
        worst = max(worst, np.abs(original - np.array(list(published.values()))).max(), distance)
        checked += 1
    print(f"{'ok   ' if worst < 0.001 else 'FALHA'} {checked} células iguais ao EOT20, maior diferença {worst * 1000:.2f} mm")
    return worst < 0.001


def fetch(url: str) -> bytes:
    with urllib.request.urlopen(url, timeout=90) as response:
        return response.read()


def analyse(station: int, first: str, last: str, clock_error_hours: int) -> tuple[dict[str, complex], float, float]:
    query = f"time,sea_level,latitude,longitude&uhslc_id={station}&time%3E={first}&time%3C={last}"
    rows = list(csv.reader(io.StringIO(fetch(f"{ERDDAP}?{query}").decode())))[2:]
    rows = [row for row in rows if row[1] not in ("", "NaN")]
    days = np.array([datetime.fromisoformat(row[0]).timestamp() for row in rows]) / 86400
    phases, factors, degrees = arguments(
        days + MODIFIED_JULIAN_1970 + clock_error_hours / 24, SEPARATED, corrections="FES"
    )
    angles = np.radians(degrees) + phases
    design = np.c_[np.ones(len(rows)), factors * np.cos(angles), factors * np.sin(angles)]
    heights = np.array([float(row[1]) for row in rows]) / 1000
    solution = np.linalg.lstsq(design, heights, rcond=None)[0][1:]
    values = solution[: len(SEPARATED)] + 1j * solution[len(SEPARATED) :]
    longitude = (float(rows[0][3]) + 180) % 360 - 180
    return {name.upper(): value for name, value in zip(SEPARATED, values)}, float(rows[0][2]), longitude


def published_by_noaa(station: int) -> tuple[dict[str, complex], float, float]:
    position = json.loads(fetch(f"{NOAA}/{station}.json"))["stations"][0]
    constants = json.loads(fetch(f"{NOAA}/{station}/harcon.json?units=metric"))["HarmonicConstituents"]
    values = {entry["name"]: entry["amplitude"] * np.exp(1j * np.radians(entry["phase_GMT"])) for entry in constants}
    return values, position["lat"], position["lng"]


def compare(atlas: Atlas, name: str, gauge: tuple[dict[str, complex], float, float]) -> bool:
    observed, latitude, longitude = gauge
    modelled, distance = atlas.constants(latitude, longitude)
    errors = np.array([abs(observed[key] - modelled[key]) for key in COMPARED])
    rss = float(np.sqrt((errors**2).sum() / 2))
    limit = MAXIMUM_RSS_INSIDE_BAY_M.get(name, MAXIMUM_RSS_M)
    passed = rss < limit
    detail = ", ".join(
        f"{key} {abs(modelled[key]):.3f} m {np.degrees(np.angle(modelled[key])) % 360:.0f}° "
        f"(marégrafo {abs(observed[key]):.3f} m {np.degrees(np.angle(observed[key])) % 360:.0f}°)"
        for key in ("M2", "S2", "K1", "O1")
    )
    print(f"{'ok   ' if passed else 'FALHA'} {name}: erro combinado {rss * 100:.1f} cm (limite {limit * 100:.0f}), a {distance:.0f} km do modelo. {detail}")
    return passed


def main() -> None:
    parser = argparse.ArgumentParser(description="Verifica o atlas de marés contra a fonte e contra marégrafos.")
    parser.add_argument("--root", type=Path, default=OUTPUT)
    options = parser.parse_args()
    atlas = Atlas(options.root)
    results = [check_tiles(atlas), check_source(atlas)]
    for name, station in UHSLC_GAUGES.items():
        results.append(compare(atlas, name, analyse(*station)))
    for name, station in NOAA_GAUGES.items():
        results.append(compare(atlas, name, published_by_noaa(station)))
    if not all(results):
        raise SystemExit("Verificação com falhas.")
    print("Verificação concluída sem falhas.")


if __name__ == "__main__":
    main()
