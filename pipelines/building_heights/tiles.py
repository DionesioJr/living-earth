import json
import os
import sys
import zlib
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1] / "buildings"))

from regions import DATA, REGIONS

INPUT_REGIONS = Path(os.environ.get("EARTH_REGIONS", DATA / "regions"))
OUTPUT = Path(os.environ.get("EARTH_BUILDING_HEIGHTS", DATA))
LEVEL = 14
TILE_DEGREES = 180 / 2**LEVEL


def input_folder(region: str) -> Path:
    return INPUT_REGIONS / region / "buildings"


def output_folder(region: str) -> Path:
    return OUTPUT / "regions" / region / "buildings"


def cache_folder(region: str) -> Path:
    return OUTPUT / "source/building_heights" / region


def tile_keys(region: str) -> list[tuple[int, int]]:
    return sorted((int(path.parent.name), int(path.stem)) for path in input_folder(region).glob("*/*.bin"))


def read_buildings(folder: Path, key: tuple[int, int]) -> list[dict]:
    path = folder / str(key[0]) / f"{key[1]}.bin"
    if not path.exists():
        return []
    return json.loads(zlib.decompress(path.read_bytes()))["buildings"]


def write_atomically(path: Path, content: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_bytes(content)
    temporary.replace(path)


def region_argument(parser) -> None:
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--workers", type=int, default=8)
