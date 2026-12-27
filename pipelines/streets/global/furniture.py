import argparse
import json
import os
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor

import numpy as np
import pyarrow as pa
import pyarrow.compute as pc
import pyarrow.parquet as pq

import codec
import overture
import roads

KINDS = {"traffic_signals": 0, "crossing": 1, "pedestrian_crossing": 1}
COLUMNS = ["class", "bbox"]


def points_of(s3, path):
    metadata = pq.read_metadata(path, filesystem=s3)

    def one(group):
        table = overture.read_group(s3, path, metadata, group, COLUMNS)
        table = table.filter(pc.is_in(table["class"], pa.array(list(KINDS)))).combine_chunks()
        if not table.num_rows:
            return np.empty((0, 3), np.int64)
        box = table["bbox"].combine_chunks()
        x = (box.field("xmin").to_numpy(zero_copy_only=False) + box.field("xmax").to_numpy(zero_copy_only=False)) / 2
        y = (box.field("ymin").to_numpy(zero_copy_only=False) + box.field("ymax").to_numpy(zero_copy_only=False)) / 2
        kinds = np.array([KINDS[name] for name in table["class"].to_pylist()])
        units = np.round(np.column_stack((x, y)).astype(float) * roads.UNITS).astype(np.int64)
        return np.column_stack((kinds, units))

    with ThreadPoolExecutor(24) as pool:
        found = list(pool.map(one, range(metadata.num_row_groups)))
    return np.concatenate(found)


def records_of(found):
    columns, rows = roads.cells_of(found[:, 1:], roads.NEAR_CELL_LEVEL)
    size = 180.0 / (1 << roads.NEAR_CELL_LEVEL)
    deltas = found[:, 1:] - np.column_stack((
        np.round((-180.0 + columns * size) * roads.UNITS),
        np.round((90.0 - rows * size) * roads.UNITS),
    )).astype(np.int64)
    coded, offsets = codec.varints(codec.zigzag(deltas.ravel()))
    cells = defaultdict(list)
    for index, (kind, column, row) in enumerate(zip(found[:, 0].tolist(), columns.tolist(), rows.tolist())):
        x, y, cell = roads.file_of(column, row, roads.NEAR_FILE_LEVEL, roads.NEAR_CELL_LEVEL)
        cells[x, y, cell].append(bytes((kind,)) + coded[offsets[2 * index]:offsets[2 * index + 2]])
    files = defaultdict(list)
    for (x, y, cell), parts in cells.items():
        files[x, y].append(codec.record(cell, b"".join(parts)))
    return files


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("output")
    arguments.add_argument("work")
    options = arguments.parse_args()
    state_path = os.path.join(options.work, "furniture.json")
    state = {"done": [], "signals": 0, "crossings": 0}
    if os.path.exists(state_path):
        with open(state_path) as source:
            state = json.load(source)
    s3 = overture.storage()
    paths = overture.part_paths(s3, overture.INFRASTRUCTURE)
    for index, path in enumerate(paths):
        if index in state["done"]:
            continue
        found = points_of(s3, path)
        if len(found):
            for (x, y), records in records_of(found).items():
                folder = os.path.join(options.output, "furniture", str(x))
                os.makedirs(folder, exist_ok=True)
                with open(os.path.join(folder, f"{y}.bin"), "ab") as target:
                    target.write(b"".join(records))
        state["signals"] += int((found[:, 0] == 0).sum())
        state["crossings"] += int((found[:, 0] == 1).sum())
        state["done"].append(index)
        with open(state_path, "w") as target:
            json.dump(state, target)
        print(f"{len(state['done'])}/{len(paths)} signals {state['signals']} crossings {state['crossings']}", flush=True)


if __name__ == "__main__":
    main()
