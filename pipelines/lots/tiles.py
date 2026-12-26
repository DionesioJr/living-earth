import json
import math
import os
import sys
import zlib
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1] / "buildings"))

from regions import DATA, REGIONS

INPUT_REGIONS = Path(os.environ.get("EARTH_REGIONS", DATA / "regions"))
STREET_REGIONS = Path(os.environ.get("EARTH_STREETS", INPUT_REGIONS))
OUTPUT = Path(os.environ.get("EARTH_LOTS", DATA))
TILE_DEGREES = 180 / 2**14
METRES_PER_DEGREE = 111_195.0


def input_folder(region: str) -> Path:
    return INPUT_REGIONS / region / "buildings"


def output_folder(region: str) -> Path:
    return OUTPUT / "regions" / region / "lots"


def source_path(region: str) -> Path:
    return OUTPUT / "source/lots" / region / "openstreetmap.json.zlib"


def tile_keys(region: str) -> list[tuple[int, int]]:
    return sorted((int(path.parent.name), int(path.stem)) for path in input_folder(region).glob("*/*.bin"))


def read_tile(folder: Path, key: tuple[int, int], field: str) -> list:
    path = folder / str(key[0]) / f"{key[1]}.bin"
    if not path.exists():
        return []
    return json.loads(zlib.decompress(path.read_bytes()))[field]


def key_of(longitude: float, latitude: float) -> tuple[int, int]:
    return math.floor((longitude + 180) / TILE_DEGREES), math.floor((90 - latitude) / TILE_DEGREES)


def around(key: tuple[int, int]) -> list[tuple[int, int]]:
    return [(key[0] + dx, key[1] + dy) for dx in (-1, 0, 1) for dy in (-1, 0, 1)]


def write_atomically(path: Path, content: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_bytes(content)
    temporary.replace(path)
