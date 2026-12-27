import argparse
import json
import multiprocessing
import os
import shutil
import time
from concurrent.futures import FIRST_COMPLETED, ProcessPoolExecutor, wait

import codec
import overture
import roads

MEASURED_EVERY = 16
SMALLEST_FREE_BYTES = 2_500_000_000
PARTS_PER_FILE = 4


def load(path, empty):
    if os.path.exists(path):
        with open(path) as source:
            return json.load(source)
    return empty


def save(path, value):
    with open(path + ".new", "w") as target:
        json.dump(value, target)
    os.replace(path + ".new", path)


def append(output, state_path, state, key, files):
    paths = {os.path.join(output, group, str(x), f"{y}.bin"): data for (group, x, y), data in files.items()}
    for folder in {os.path.dirname(path) for path in paths}:
        os.makedirs(folder, exist_ok=True)
    state["pending"] = {path: os.path.getsize(path) if os.path.exists(path) else 0 for path in paths}
    save(state_path, state)
    for path, data in paths.items():
        with open(path, "ab") as target:
            target.write(data)
    state["pending"] = {}
    state["parts_done"].append(key)
    for (group, _, _), data in files.items():
        state["bytes"][group] = state["bytes"].get(group, 0) + len(data)


def undo_pending(state):
    for path, size in state.get("pending", {}).items():
        if os.path.exists(path):
            os.truncate(path, size)
    state["pending"] = {}


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("output")
    arguments.add_argument("work")
    arguments.add_argument("--minutes", type=float, default=5.0)
    arguments.add_argument("--workers", type=int, default=5)
    options = arguments.parse_args()
    os.makedirs(options.work, exist_ok=True)
    state_path = os.path.join(options.work, "segments.json")
    state = load(state_path, {"done": [], "pending": {}, "bytes": {}, "measured": {}, "measured_files": 0, "km": {}})
    undo_pending(state)
    state.setdefault("parts_done", [])
    state.setdefault("measured_parts", 0)
    paths = overture.part_paths(overture.storage(), overture.SEGMENTS)
    finished_before = set(state["parts_done"])
    whole = set(state["done"])
    every = [(index, part) for index in range(len(paths)) for part in range(PARTS_PER_FILE)]
    todo = [(index, part) for index, part in every if index not in whole and f"{index}.{part}" not in finished_before]
    deadline = time.monotonic() + options.minutes * 60
    context = multiprocessing.get_context("spawn")
    running = {}
    with ProcessPoolExecutor(options.workers, mp_context=context, max_tasks_per_child=4) as pool:
        while todo or running:
            while todo and len(running) < options.workers and time.monotonic() < deadline:
                if shutil.disk_usage(options.output if os.path.exists(options.output) else options.work).free < SMALLEST_FREE_BYTES:
                    print("STOP: disk almost full")
                    todo = []
                    break
                index, part = todo.pop(0)
                measure = index % MEASURED_EVERY == 0
                running[pool.submit(roads.process, paths[index], measure, part, PARTS_PER_FILE)] = f"{index}.{part}"
            if not running:
                break
            finished, _ = wait(running, return_when=FIRST_COMPLETED)
            for future in finished:
                key = running.pop(future)
                files, measured, lengths = future.result()
                append(options.output, state_path, state, key, files)
                if measured:
                    state["measured_parts"] += 1
                    for name, size in measured.items():
                        state["measured"][name] = state["measured"].get(name, 0) + size
                for name, length in lengths.items():
                    if roads.CLASSES.index(name) < roads.KEPT:
                        state["km"][name] = state["km"].get(name, 0) + length
                save(state_path, state)
                total = sum(state["bytes"].values())
                completed = len(state["done"]) * PARTS_PER_FILE + len(state["parts_done"])
                print(f"part {key}: {completed}/{len(every)} total {total / 1e6:.0f} MB", flush=True)
    completed = len(state["done"]) * PARTS_PER_FILE + len(state["parts_done"])
    print(f"done {completed}/{len(every)}", {k: round(v / 1e6) for k, v in state["bytes"].items()})


if __name__ == "__main__":
    main()
