import argparse
import multiprocessing
import os
import shutil
from collections import Counter
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor, as_completed

import pyarrow.parquet as pq

import build
import codec
import overture
import roads

SMALLEST_FREE_BYTES = 1_800_000_000


def wanted_groups(bounds):
    s3 = overture.storage()
    paths = overture.part_paths(s3, overture.SEGMENTS)

    def groups(path):
        return [(path, group) for group in roads.groups_inside(pq.read_metadata(path, filesystem=s3), bounds)]

    with ThreadPoolExecutor(32) as pool:
        return [item for found in pool.map(groups, paths) for item in found]


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("output")
    arguments.add_argument("work")
    arguments.add_argument("--bounds", type=float, nargs=4, required=True, metavar=("WEST", "SOUTH", "EAST", "NORTH"))
    arguments.add_argument("--workers", type=int, default=4)
    options = arguments.parse_args()
    os.makedirs(options.work, exist_ok=True)
    state_path = os.path.join(options.work, "minor.json")
    state = build.load(state_path, {"pending": {}, "parts_done": [], "bytes": {}, "km": {}})
    build.undo_pending(state)
    done = set(state["parts_done"])
    todo = {f"{os.path.basename(path)[:10]}.{group}": (path, group) for path, group in wanted_groups(options.bounds)}
    todo = {key: item for key, item in todo.items() if key not in done}
    print(len(todo), "groups to read", flush=True)
    lengths = Counter(state["km"])
    with ProcessPoolExecutor(options.workers, mp_context=multiprocessing.get_context("spawn")) as pool:
        running = {pool.submit(roads.process_minor, *item, options.bounds): key for key, item in todo.items()}
        for count, future in enumerate(as_completed(running), 1):
            files, found = future.result()
            build.append(options.output, state_path, state, running[future], files)
            lengths.update(found)
            state["km"] = dict(lengths)
            build.save(state_path, state)
            if count % 20 == 0:
                print(count, "of", len(running), round(sum(state["bytes"].values()) / 1e6), "MB", flush=True)
            if shutil.disk_usage(options.output).free < SMALLEST_FREE_BYTES:
                print("STOP: disk almost full", flush=True)
                pool.shutdown(cancel_futures=True)
                return
    paths = [
        os.path.join(folder, name)
        for folder, _, names in os.walk(os.path.join(options.output, "minor"))
        for name in names
    ]
    with ThreadPoolExecutor(8) as pool:
        total = sum(pool.map(codec.compact, paths))
    print("done", len(paths), "files", round(total / 1e6), "MB", {k: round(v) for k, v in lengths.items()})


if __name__ == "__main__":
    main()
