import os
import struct
import zlib

import numpy as np

RECORD = struct.Struct("<HI")
MAGIC = b"RDS1"
ENTRY = struct.Struct("<HII")


def varints(values):
    values = np.asarray(values, np.uint64)
    lengths = np.ones(len(values), np.int64)
    for shift in range(7, 35, 7):
        lengths += values >= (1 << shift)
    starts = np.concatenate(([0], np.cumsum(lengths)))
    out = np.zeros(starts[-1], np.uint8)
    for index in range(int(lengths.max()) if len(values) else 0):
        has = lengths > index
        byte = (values[has] >> np.uint64(7 * index)) & np.uint64(127)
        more = (lengths[has] > index + 1).astype(np.uint64) << np.uint64(7)
        out[starts[:-1][has] + index] = byte | more
    return out.tobytes(), starts


def zigzag(values):
    values = np.asarray(values, np.int64)
    return ((values << 1) ^ (values >> 63)).astype(np.uint64)


def varint(value):
    out = bytearray()
    while value >= 128:
        out.append(value & 127 | 128)
        value >>= 7
    out.append(value)
    return bytes(out)


def record(cell, payload):
    packed = zlib.compress(payload, 6)
    return RECORD.pack(cell, len(packed)) + packed


def read_records(data):
    cells = {}
    at = 0
    while at < len(data):
        cell, length = RECORD.unpack_from(data, at)
        at += RECORD.size
        cells.setdefault(cell, []).append(zlib.decompress(data[at:at + length]))
        at += length
    return cells


def compact(path):
    with open(path, "rb") as source:
        data = source.read()
    if data[:4] == MAGIC:
        return len(data)
    cells = read_records(data)
    packed = [(cell, zlib.compress(b"".join(parts), 9)) for cell, parts in sorted(cells.items())]
    head = [MAGIC, struct.pack("<H", len(packed))]
    at = 4 + 2 + ENTRY.size * len(packed)
    for cell, chunk in packed:
        head.append(ENTRY.pack(cell, at, len(chunk)))
        at += len(chunk)
    with open(path + ".new", "wb") as target:
        target.write(b"".join(head + [chunk for _, chunk in packed]))
    os.replace(path + ".new", path)
    return at
