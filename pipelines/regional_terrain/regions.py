import argparse
from dataclasses import dataclass
from pathlib import Path

DATA = Path(__file__).resolve().parents[2] / "data"


@dataclass(frozen=True)
class Region:
    bounds: tuple[float, float, float, float]
    north: int
    west: int
    cell_rows: int
    cell_columns: int
    output: Path
    places: dict[str, tuple[float, float]]
    known_issues: tuple[dict[str, str | float], ...] = ()

    def cell(self, row: int, column: int) -> str:
        return f"S{-self.north + row + 1:02}_00_W{-self.west - column:03}_00"


REGIONS = {
    "recife": Region(
        bounds=(-35.4, -8.6, -34.7, -7.5),
        north=-7,
        west=-36,
        cell_rows=3,
        cell_columns=2,
        output=DATA / "regions/recife/terrain",
        places={
            "Marco Zero": (-8.0631, -34.8711),
            "Alto da Sé": (-8.0135, -34.8506),
            "Morro a oeste": (-8.204167, -35.395833),
            "Alto-mar": (-8.1, -34.75),
        },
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
}


def selected_region() -> Region:
    parser = argparse.ArgumentParser()
    parser.add_argument("region", nargs="?", choices=REGIONS, default="recife", help="região a processar")
    return REGIONS[parser.parse_args().region]
