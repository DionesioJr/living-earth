# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "scipy>=1.14"]
# ///
import argparse
import json
import zlib
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path

import numpy as np
import rasterio

from build import accuracy, sand_path
from build import REGIONS
from sources import TILE_CELLS, region_terrain

_spec = spec_from_file_location("sand_download", Path(__file__).with_name("download.py"))
_sand = module_from_spec(_spec)
_spec.loader.exec_module(_sand)
DATA = _sand.DATA

SAMPLES = TILE_CELLS + 1
LARGEST_FOLDER_BYTES = 20_000_000
MOST_FALSE_SAND = 0.15
LEAST_SAND_FOUND = {"boaviagem": 0.6, "olinda": 0.5, "galinhas": 0.5, "noronha": 0.6}
PLACES = {
    "aracaju": {
        "Praia de Atalaia, areia": (-10.9900, -37.0459, True),
        "Praça Fausto Cardoso": (-10.9128, -37.0503, False),
        "Aeroporto": (-10.9840, -37.0703, False),
    },
    "joao_pessoa": {
        "Praia de Cabo Branco, areia": (-7.1330, -34.8206, True),
        "Aeroporto Castro Pinto": (-7.1458, -34.9486, False),
        "Parque Solon de Lucena": (-7.1215, -34.8785, False),
    },
    "recife": {
        "Boa Viagem, areia": (-8.1185, -34.8939, True),
        "Aeroporto do Recife": (-8.1264, -34.9230, False),
        "Terraplenagem em Paulista": (-7.9235, -34.8405, False),
        "Marco Zero": (-8.0631, -34.8711, False),
        "Porto de Suape, pátio de contêineres": (-8.3940, -34.9650, False),
    },
    "fernando_de_noronha": {
        "Praia do Sancho": (-3.8549, -32.4441, True),
        "Aeroporto": (-3.8549, -32.4233, False),
        "Morro do Pico": (-3.8456, -32.4242, False),
    },
}


def read_tile(folder: Path, level: int, x: int, y: int) -> np.ndarray:
    content = zlib.decompress((folder / str(level) / str(x) / f"{y}.bin").read_bytes())
    return np.frombuffer(content, np.uint8).reshape(SAMPLES, SAMPLES)


def verify(name: str, regions: Path) -> bool:
    folder = regions / name / "ground_cover"
    metadata = json.loads((folder / "metadata.json").read_text())
    terrain, tiles = region_terrain(name)
    correct = all(metadata[key] == terrain[key] for key in ("min_level", "max_level", "bounds", "tile_samples"))
    correct &= len(metadata["color_linear"]) == 3 and all(0 < value < 1 for value in metadata["color_linear"])
    size = sum(path.stat().st_size for path in folder.rglob("*") if path.is_file())
    correct &= size < LARGEST_FOLDER_BYTES
    print(f"Região {name}: {size / 1e6:.2f} MB, cor {metadata['color_linear']}")
    for level, group in tiles.items():
        published = {(x, y): read_tile(folder, level, x, y) for x, y in group}
        divergent = sum(
            not np.array_equal(samples[:, -1], published[x + 1, y][:, 0]) for (x, y), samples in published.items() if (x + 1, y) in published
        ) + sum(
            not np.array_equal(samples[-1], published[x, y + 1][0]) for (x, y), samples in published.items() if (x, y + 1) in published
        )
        correct &= divergent == 0
        covered = sum(float(samples[:-1, :-1].sum()) for samples in published.values()) / 255
        hectare = (180 / 2**level / TILE_CELLS * 111_320) ** 2 / 10_000
        print(f"  nível {level}: {len(group)} blocos, {divergent} bordas divergentes, {covered * hectare:.0f} ha de areia")
    with rasterio.open(sand_path(name, regions)) as dataset:
        for place, (latitude, longitude, expected) in PLACES[name].items():
            row, column = dataset.index(longitude, latitude)
            found = bool(dataset.read(1, window=((row - 3, row + 4), (column - 3, column + 4))).any())
            correct &= found == expected
            print(f"  {place}: {'areia' if found else 'sem areia'}, esperado {'areia' if expected else 'sem areia'}")
    for site, measured in accuracy(name, regions).items():
        print(f"  {site}: {measured['sand_found']:.0%} da areia traçada, {measured['false_sand']:.0%} de areia falsa")
        if site in LEAST_SAND_FOUND:
            correct &= measured["sand_found"] >= LEAST_SAND_FOUND[site] and measured["false_sand"] <= MOST_FALSE_SAND
    return bool(correct)


def main() -> None:
    parser = argparse.ArgumentParser(description="Verifica as máscaras de areia publicadas.")
    parser.add_argument("regions", nargs="*", default=list(REGIONS))
    parser.add_argument("--regions-output", type=Path, default=DATA / "regions", help="pasta das regiões verificadas")
    options = parser.parse_args()
    if not all([verify(name, options.regions_output) for name in options.regions]):
        raise SystemExit("Verificação com falhas.")
    print("Verificação concluída sem falhas.")


if __name__ == "__main__":
    main()
