import argparse
import json
import math
import zlib
from pathlib import Path

TILE_DEGREES = 180 / 2**14
METRES_PER_DEGREE = 111_320
REACH_M = 70.0


def touches(tile: tuple[int, int], quay: list) -> bool:
    x, y = tile
    west, north = x * TILE_DEGREES - 180, 90 - y * TILE_DEGREES
    tall = REACH_M / METRES_PER_DEGREE
    wide = tall / math.cos(math.radians(north))
    longitudes, latitudes = zip(*quay)
    return (min(longitudes) < west + TILE_DEGREES + wide and max(longitudes) > west - wide
            and min(latitudes) < north + tall and max(latitudes) > north - TILE_DEGREES - tall)


def share_quays(tiles: dict) -> int:
    quays = [(home, quay) for home, content in tiles.items() for quay in content["quays"]]
    for tile, content in tiles.items():
        content["nearby_quays"] = [quay for home, quay in quays if home != tile and touches(tile, quay)]
    return sum(len(content["nearby_quays"]) for content in tiles.values())


def main() -> None:
    parser = argparse.ArgumentParser(description="Faz o nível do cais valer também nos blocos vizinhos.")
    parser.add_argument("folder", type=Path, help="pasta city_details pronta, alterada no lugar")
    folder = parser.parse_args().folder
    paths = {(int(path.parent.name), int(path.stem)): path for path in folder.glob("*/*.bin")}
    tiles = {tile: json.loads(zlib.decompress(path.read_bytes())) for tile, path in paths.items()}
    shared = share_quays(tiles)
    for tile, content in tiles.items():
        if content["nearby_quays"]:
            text = json.dumps(content, ensure_ascii=False, separators=(",", ":"))
            paths[tile].write_bytes(zlib.compress(text.encode(), 9))
    print(f"{len(tiles)} blocos, {shared} trechos de cais compartilhados com vizinhos")


if __name__ == "__main__":
    main()
