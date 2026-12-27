# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy"]
# ///
import argparse
import json
import struct
from pathlib import Path

import numpy as np

ROCKS = ("boulder_01", "namaqualand_boulder_03", "rock_07", "rock_09", "stone_01")
NEAR_TRIANGLES, FAR_TRIANGLES = 180, 44
TARGET = Path(__file__).resolve().parents[2] / "assets" / "rocks" / "rocks.bin"
TYPES = {5123: np.uint16, 5125: np.uint32, 5126: np.float32}
SIZES = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}


def accessor(document: dict, data: bytes, index: int) -> np.ndarray:
    item = document["accessors"][index]
    view = document["bufferViews"][item["bufferView"]]
    kind, width = TYPES[item["componentType"]], SIZES[item["type"]]
    start = view.get("byteOffset", 0) + item.get("byteOffset", 0)
    stride = view.get("byteStride") or width * np.dtype(kind).itemsize
    raw = np.frombuffer(data, np.uint8, stride * (item["count"] - 1) + width * np.dtype(kind).itemsize, start)
    rows = np.stack([np.frombuffer(raw[i * stride:i * stride + width * np.dtype(kind).itemsize].tobytes(), kind)
                     for i in range(item["count"])])
    return rows.reshape(-1) if width == 1 else rows


def read(folder: Path, name: str) -> tuple[np.ndarray, np.ndarray]:
    document = json.loads((folder / f"{name}.gltf").read_text(encoding="utf-8"))
    data = (folder / f"{name}.bin").read_bytes()
    primitive = document["meshes"][0]["primitives"][0]
    points = accessor(document, data, primitive["attributes"]["POSITION"]).astype(float)
    indices = accessor(document, data, primitive["indices"]).astype(np.int64)
    return points[:, [0, 2, 1]] * [1, -1, 1], indices.reshape(-1, 3)


def clustered(points: np.ndarray, faces: np.ndarray, cell: float) -> tuple[np.ndarray, np.ndarray]:
    keys = np.floor(points / cell).astype(np.int64)
    _, owner = np.unique(keys, axis=0, return_inverse=True)
    owner = owner.reshape(-1)
    counts = np.bincount(owner)
    merged = np.stack([np.bincount(owner, points[:, axis]) / counts for axis in range(3)], axis=1)
    kept = owner[faces]
    kept = kept[(kept[:, 0] != kept[:, 1]) & (kept[:, 1] != kept[:, 2]) & (kept[:, 0] != kept[:, 2])]
    _, first = np.unique(np.sort(kept, axis=1), axis=0, return_index=True)
    kept = kept[first]
    used, renumbered = np.unique(kept, return_inverse=True)
    return merged[used], renumbered.reshape(-1, 3)


def reduced(points: np.ndarray, faces: np.ndarray, target: int) -> tuple[np.ndarray, np.ndarray]:
    low, high = 0.01, 0.8
    for _ in range(24):
        middle = (low + high) / 2
        if len(clustered(points, faces, middle)[1]) > target:
            low = middle
        else:
            high = middle
    return clustered(points, faces, high)


def main() -> None:
    parser = argparse.ArgumentParser(description="Reduz as pedras escaneadas do Poly Haven.")
    parser.add_argument("--from", dest="source", type=Path, required=True)
    folder = parser.parse_args().source
    packed = bytearray()
    for name in ROCKS:
        points, faces = read(folder, name)
        low, high = points.min(axis=0), points.max(axis=0)
        width = (high - low)[:2].max()
        points = (points - [*(low + high)[:2] / 2, low[2]]) / width
        for target in (NEAR_TRIANGLES, FAR_TRIANGLES):
            small, triangles = reduced(points, faces, target)
            packed += struct.pack("<II", len(small), len(triangles))
            packed += small.astype("<f4").tobytes() + triangles.astype("<u2").tobytes()
            print(name, len(small), len(triangles), np.round(small.max(axis=0), 2))
    TARGET.write_bytes(packed)


if __name__ == "__main__":
    main()
