# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy>=2", "pillow>=11", "pyproj>=3.7", "rasterio>=1.4", "scipy>=1.14", "shapely>=2.1"]
# ///
import json
import shutil
import sys
import threading
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

import numpy

import build
import sample
import scenes_cache
from city_registry import DATA, REFERENCE

CITY = "rio_de_janeiro"
WORK = DATA / "work" / CITY


def resumable_scene(area, scene: str, work: Path) -> numpy.ndarray:
    path = work / f"{area.name}_{scene}.npy"
    if not path.exists():
        partial = path.with_name("partial_" + path.name)
        marks = path.with_suffix(".blocks.json")
        done = set(json.loads(marks.read_text())) if marks.exists() and partial.exists() else set()
        image = numpy.lib.format.open_memmap(partial, "r+" if done else "w+", numpy.uint8, (3, area.height, area.width))
        local = threading.local()
        blocks = list(area.blocks())
        with ThreadPoolExecutor(scenes_cache.READERS) as pool:
            jobs = {pool.submit(scenes_cache.read_block, area, scene, local, block): number
                    for number, block in enumerate(blocks) if number not in done}
            for job in as_completed(jobs):
                rows, columns = blocks[jobs[job]]
                image[:, rows, columns] = job.result()
                image.flush()
                done.add(jobs[job])
                marks.write_text(json.dumps(sorted(done)))
                print(f"{area.name} {scene}: bloco {len(done)} de {len(blocks)}. Faltam blocos", flush=True)
        del image
        partial.replace(path)
        marks.unlink(missing_ok=True)
    return numpy.load(path, mmap_mode="r")


def main() -> None:
    composed = WORK / "ground" / CITY
    (composed / CITY).mkdir(parents=True, exist_ok=True)
    for name in (WORK / "colors" / CITY).iterdir():
        if name.name.startswith(("reference", "calibration_")) and not (composed / CITY / name.name).exists():
            shutil.copy(name, composed / CITY / name.name)
    build.cached_scene = resumable_scene
    scenes_cache.READERS = 3
    sample.READ_ATTEMPTS, sample.RETRY_SECONDS = 12, 20
    sys.argv = [sys.argv[0], "--region", CITY, "--data", str(DATA), "--work", str(composed),
                "--output", str(DATA / "regions")]
    build.main()
    shutil.copy(REFERENCE / "regions/recife/ground_color/detail.png", DATA / f"regions/{CITY}/ground_color/detail.png")


if __name__ == "__main__":
    main()
