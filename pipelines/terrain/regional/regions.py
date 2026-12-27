import argparse
import json
import math
import os
from dataclasses import dataclass
from pathlib import Path

DATA = Path(__file__).resolve().parents[3] / "data"
REGIONS_DIR = Path(os.environ.get("EARTH_REGIONS", DATA / "regions"))
CAPITALS = json.loads((Path(__file__).resolve().parents[2] / "capitals.json").read_text())
TILE_DEGREES = 180 / 2**8
CELL_MARGIN = 1 / 60


@dataclass(frozen=True)
class Summit:
    name: str
    latitude: float
    longitude: float
    published_height: float


@dataclass(frozen=True)
class Region:
    bounds: tuple[float, float, float, float]
    north: int
    west: int
    cell_rows: int
    cell_columns: int
    output: Path
    places: dict[str, tuple[float, float]]
    ocean_cells: frozenset[str] = frozenset()
    inland: bool = False
    summits: tuple[Summit, ...] = ()
    known_issues: tuple[dict[str, str | float], ...] = ()

    def cell(self, row: int, column: int) -> str:
        south, west = self.north - row - 1, self.west + column
        return f"{'S' if south < 0 else 'N'}{abs(south):02}_00_{'W' if west < 0 else 'E'}{abs(west):03}_00"


REGIONS = {
    "recife": Region(
        bounds=(-35.4, -8.6, -34.7, -7.5),
        north=-7,
        west=-36,
        cell_rows=3,
        cell_columns=2,
        output=DATA / "regions/recife/terrain_surface",
        places={
            "Marco Zero": (-8.0631, -34.8711),
            "Alto da Sé": (-8.0135, -34.8506),
            "Morro a oeste": (-8.204167, -35.395833),
            "Alto-mar": (-8.1, -34.75),
        },
        ocean_cells=frozenset({"S10_00_W035_00"}),
    ),
    "fernando_de_noronha": Region(
        bounds=(-32.70, -4.05, -32.15, -3.65),
        north=-3,
        west=-34,
        cell_rows=2,
        cell_columns=3,
        output=DATA / "regions/fernando_de_noronha/terrain",
        places={
            "Morro do Pico": (-3.8456, -32.4242),
            "Aeroporto": (-3.8549, -32.4233),
            "Alto-mar": (-3.70, -32.60),
        },
        ocean_cells=frozenset({"S04_00_W032_00", "S05_00_W034_00", "S05_00_W033_00", "S05_00_W032_00"}),
        known_issues=(
            {
                "place": "Morro do Pico",
                "latitude": -3.8448,
                "longitude": -32.4215,
                "published_height_m": 323,
                "published_height_source": "OpenStreetMap (other publications state 321 m)",
                "obtained_height_m": 210,
                "error_m": -113,
                "cause": "Copernicus GLO-30 marks most of the cliff as filled from an auxiliary source",
                "alternatives_checked": (
                    "Highest value near the summit: NASADEM 225 m, AW3D30 228 m, SRTM GL1 242 m. "
                    "NASADEM on the filled cells was rejected: small gain and worse seams against an independent lidar"
                ),
            },
        ),
    ),
    "everest": Region(
        bounds=(86.6, 27.7, 87.2, 28.25),
        north=29,
        west=86,
        cell_rows=2,
        cell_columns=2,
        output=DATA / "regions/everest/terrain",
        places={},
        inland=True,
        summits=(
            Summit("Everest", 27.9880614, 86.92521, 8848.86),
            Summit("Lhotse", 27.9619855, 86.9325045, 8516),
        ),
    ),
    "rio_de_janeiro": Region(
        bounds=(-43.75, -23.15, -42.95, -22.75),
        north=-22,
        west=-45,
        cell_rows=2,
        cell_columns=3,
        output=DATA / "regions/rio_de_janeiro/terrain",
        places={"Alto-mar": (-23.10, -43.20)},
        summits=(
            Summit("Pico da Tijuca", -22.9440031, -43.2867068, 1021),
            Summit("Pão de Açúcar", -22.9494891, -43.1561568, 392),
            Summit("Corcovado", -22.9519478, -43.210579, 710),
            Summit("Pedra da Gávea", -22.998982, -43.2829733, 844),
        ),
    ),
    "aconcagua": Region(
        bounds=(-70.35, -32.95, -69.65, -32.35),
        north=-32,
        west=-72,
        cell_rows=2,
        cell_columns=3,
        output=DATA / "regions/aconcagua/terrain",
        places={},
        inland=True,
        summits=(Summit("Aconcágua", -32.6531487, -70.0119607, 6960.8),),
    ),
}


def capital_region(
    name: str, bounds: tuple[float, float, float, float], ocean_cells: list[str], inland: bool
) -> Region:
    west, south, east, north = bounds
    first = math.floor((west + 180) / TILE_DEGREES) * TILE_DEGREES - 180 - CELL_MARGIN
    last = math.ceil((east + 180) / TILE_DEGREES) * TILE_DEGREES - 180 + CELL_MARGIN
    top = 90 - math.floor((90 - north) / TILE_DEGREES) * TILE_DEGREES + CELL_MARGIN
    bottom = 90 - math.ceil((90 - south) / TILE_DEGREES) * TILE_DEGREES - CELL_MARGIN
    return Region(
        bounds=bounds,
        north=math.ceil(top),
        west=math.floor(first),
        cell_rows=math.ceil(top) - math.floor(bottom),
        cell_columns=math.ceil(last) - math.floor(first),
        output=REGIONS_DIR / name / "terrain",
        places={},
        ocean_cells=frozenset(ocean_cells),
        inland=inland,
    )


REGIONS |= {
    name: capital_region(
        name, tuple(capital["bounds"]), capital.get("ocean_cells", []), capital.get("inland", False)
    )
    for name, capital in CAPITALS.items()
    if name not in REGIONS
}


def selected_region() -> Region:
    parser = argparse.ArgumentParser()
    parser.add_argument("region", nargs="?", choices=REGIONS, default="recife", help="região a processar")
    return REGIONS[parser.parse_args().region]
