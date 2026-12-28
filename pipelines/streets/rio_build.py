# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "shapely==2.1.2", "scipy>=1.14"]
# ///
import pickle
import sys
import time
from concurrent.futures import ProcessPoolExecutor

import build
import fronts
from regions import DATA

WORK = DATA / "work/rio_de_janeiro/refine"
BLOCK = 8000
STOP_AFTER_S = 420.0
STARTED = time.monotonic()


def resumable_map(self, function, items: list) -> list:
    WORK.mkdir(parents=True, exist_ok=True)
    found = []
    pool = None
    for start in range(0, len(items), BLOCK):
        path = WORK / f"{function.__name__}_{start:08}.pickle"
        if path.exists():
            found += pickle.loads(path.read_bytes())
            continue
        if time.monotonic() - STARTED > STOP_AFTER_S:
            print(f"Faltam partes de {function.__name__}: {start} de {len(items)}. Rode de novo.", flush=True)
            if pool:
                pool.shutdown()
            sys.exit(3)
        pool = pool or ProcessPoolExecutor(4, initializer=fronts.start_worker, initargs=(self.folder,))
        part = list(pool.map(fronts.in_worker, [(function, item) for item in items[start : start + BLOCK]],
                             chunksize=200))
        path.write_bytes(pickle.dumps(part, pickle.HIGHEST_PROTOCOL))
        print(f"{function.__name__}: {start + len(part)} de {len(items)}", flush=True)
        found += part
    if pool:
        pool.shutdown()
    return found


if __name__ == "__main__":
    fronts.Fronts.map = resumable_map
    build.main()
