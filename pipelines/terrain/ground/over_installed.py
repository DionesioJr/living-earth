# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "scipy>=1.14"]
# ///
import json
import sys
import zlib
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "regional"))

from regions import selected_region
from sources import read_copernicus

SPEC = spec_from_file_location("regional_build", Path(__file__).resolve().parents[1] / "regional/build.py")
regional = module_from_spec(SPEC)
SPEC.loader.exec_module(regional)


def corrected_tile(path: Path, delta: np.ndarray) -> bytes:
    cells = regional.TILE_CELLS + 1
    heights = np.frombuffer(zlib.decompress(path.read_bytes()), "<i2").reshape(cells, cells)
    return zlib.compress(np.rint(heights + delta).astype("<i2").tobytes(), 6)


def main() -> None:
    region = selected_region()
    metadata_path = region.output / "metadata.json"
    metadata = json.loads(metadata_path.read_text(encoding="utf-8"))
    if "GEDTM30" in metadata["source"]:
        print("Relevo já corrigido.")
        return
    surface, _ = read_copernicus(region)
    grid = regional.build_finest(region, surface)
    del surface
    before = grid.copy()
    correction = regional.bare_ground(region, grid, *regional.node_positions(region))
    delta, margin = grid - before, regional.MAX_LEVEL_MARGIN
    del grid, before
    first_columns, first_rows = regional.tile_range(region, regional.MIN_LEVEL)
    for level in range(regional.MAX_LEVEL, regional.MIN_LEVEL - 1, -1):
        scale = 2 ** (level - regional.MIN_LEVEL)
        columns, rows = regional.tile_range(region, level)
        changed = 0
        for x in columns:
            for y in rows:
                top = (y - first_rows.start * scale) * regional.TILE_CELLS + margin
                left = (x - first_columns.start * scale) * regional.TILE_CELLS + margin
                part = delta[top : top + regional.TILE_CELLS + 1, left : left + regional.TILE_CELLS + 1]
                path = region.output / str(level) / str(x) / f"{y}.bin"
                regional.write_atomically(path, corrected_tile(path, part))
                changed += 1
        print(f"Nível {level}: {changed} blocos, maior correção {float(np.abs(delta).max()):.1f} m", flush=True)
        if level > regional.MIN_LEVEL:
            delta, margin = regional.coarsen(delta), margin // 2 - 1
    metadata["source"] += "; " + correction["source"]
    metadata["attribution"] += " " + correction["attribution"]
    metadata["license"] = correction["license"]
    metadata["data_timestamp"] = correction["data_timestamp"] + "; GEBCO_2026"
    regional.write_atomically(metadata_path, (json.dumps(metadata, indent=2, ensure_ascii=False) + "\n").encode())


if __name__ == "__main__":
    main()
