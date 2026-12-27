import bisect
import gc
import math
import os
import time
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor

import numpy as np
import pyarrow as pa
import pyarrow.compute as pc
import pyarrow.parquet as pq

import codec
import overture

UNITS = 100_000
TOLERANCE_M = 3.0
METRES_PER_DEGREE = 111_320.0
CLASSES = [
    "motorway", "trunk", "primary", "secondary", "tertiary", "unclassified", "residential",
    "living_street", "service", "track", "footway", "path", "cycleway", "pedestrian", "steps",
    "bridleway", "unknown",
]
MAJOR = 5
KEPT = 8
LINE_LAYERS = {"mid": (4, 8, 100, 4), "far": (1, 3, 1000, 3)}
NEAR_FILE_LEVEL = 8
NEAR_CELL_LEVEL = 13
LINK, BRIDGE, TUNNEL, ONEWAY = 1, 2, 4, 8
COLUMNS = ["geometry", "subtype", "class", "subclass", "names.primary", "road_flags", "access_restrictions"]
CROSSINGS = {"crosswalk", "cycle_crossing"}
SURFACE_SHIFT = 4
SURFACES = {"paved": 1, "unpaved": 2, "gravel": 3, "dirt": 4, "paving_stones": 5, "metal": 6}
MOTOR_MODES = {"vehicle", "motor_vehicle", "car"}


def simplify(points, counts, tolerance_m):
    keep = np.ones(len(points), bool)
    owner = np.repeat(np.arange(len(counts)), counts)
    narrow = np.cos(np.radians(points[:, 1]))
    metres = np.column_stack((points[:, 0] * narrow, points[:, 1])) * METRES_PER_DEGREE
    for sweep in range(6):
        alive = np.flatnonzero(keep)
        if len(alive) < 3:
            break
        middle = np.arange(1 + sweep % 2, len(alive) - 1, 2)
        before, here, after = alive[middle - 1], alive[middle], alive[middle + 1]
        inside = owner[before] == owner[after]
        chord = metres[after] - metres[before]
        offset = metres[here] - metres[before]
        length = np.hypot(chord[:, 0], chord[:, 1])
        away = np.abs(chord[:, 0] * offset[:, 1] - chord[:, 1] * offset[:, 0]) / np.maximum(length, 1e-9)
        short = length < 1e-3
        away[short] = np.hypot(offset[short, 0], offset[short, 1])
        keep[here[inside & (away < tolerance_m) & (length < 400.0)]] = False
    kept_counts = np.bincount(owner[keep], minlength=len(counts))
    return points[keep], kept_counts


def direction_of(restrictions):
    if not restrictions:
        return 0
    for rule in restrictions:
        when = rule["when"]
        if rule["access_type"] != "denied" or rule["between"] or not when or not when["heading"]:
            continue
        if when["during"] or when["using"] or when["recognized"] or when["vehicle"]:
            continue
        if when["mode"] and not MOTOR_MODES & set(when["mode"]):
            continue
        return 1 if when["heading"] == "backward" else -1
    return 0


def split_by_flags(line, flags):
    ranges = []
    for rule in flags:
        values = rule["values"]
        bits = (BRIDGE if "is_bridge" in values else 0) | (TUNNEL if "is_tunnel" in values else 0)
        if bits:
            start, end = rule["between"] or (0.0, 1.0)
            ranges.append((max(start, 0.0), min(end, 1.0), bits))
    if not ranges:
        return [(line, 0)]
    points = line.tolist()
    narrow = math.cos(math.radians(points[0][1] / UNITS))
    walked = [0.0]
    for (x0, y0), (x1, y1) in zip(points, points[1:]):
        walked.append(walked[-1] + math.hypot((x1 - x0) * narrow, y1 - y0))
    total = walked[-1]
    if total <= 0:
        return [(line, 0)]
    walked = [value / total for value in walked]

    def at(share):
        after = min(max(bisect.bisect_left(walked, share), 1), len(walked) - 1)
        before = after - 1
        span = walked[after] - walked[before]
        part = (share - walked[before]) / span if span > 0 else 0.0
        return [round(a + (b - a) * part) for a, b in zip(points[before], points[after])]

    cuts = sorted({0.0, 1.0, *(end for rule in ranges for end in rule[:2])})
    pieces = []
    for start, end in zip(cuts, cuts[1:]):
        if end - start < 1e-6:
            continue
        middle = (start + end) / 2
        bits = 0
        for low, high, value in ranges:
            if low <= middle <= high:
                bits |= value
        inner = points[bisect.bisect_right(walked, start):bisect.bisect_left(walked, end)]
        if pieces and pieces[-1][1] == bits:
            pieces[-1][0].extend(inner + [at(end)])
        else:
            pieces.append(([at(start), *inner, at(end)], bits))
    return [(np.array(part, np.int64), bits) for part, bits in pieces]


def rows_where(column, parents, mask):
    rows = pc.unique(parents.filter(mask, null_selection_behavior="drop"))
    return dict(zip(rows.to_pylist(), column.take(rows).to_pylist()))


def bridged(column):
    rules = pc.list_flatten(column)
    values = pc.struct_field(rules, "values")
    found = pc.is_in(pc.list_flatten(values), pa.array(["is_bridge", "is_tunnel"]))
    inside = pc.list_parent_indices(values).filter(found)
    return rows_where(column, pc.list_parent_indices(column).take(inside), pa.array(np.ones(len(inside), bool)))


def one_way_rules(column):
    rules = pc.list_flatten(column)
    heading = pc.is_valid(pc.struct_field(rules, ["when", "heading"]))
    denied = pc.equal(pc.struct_field(rules, "access_type"), "denied")
    return rows_where(column, pc.list_parent_indices(column), pc.and_(heading, denied))


def surface_code(rules):
    lengths = defaultdict(float)
    for rule in rules or []:
        start, end = rule["between"] or (0.0, 1.0)
        lengths[SURFACES.get(rule["value"], 0)] += end - start
    return max(lengths, key=lengths.get) if lengths else 0


def inside(table, bounds):
    west, south, east, north = bounds
    box = table["bbox"].combine_chunks()
    across = pc.and_(pc.less(box.field("xmin"), east), pc.greater(box.field("xmax"), west))
    along = pc.and_(pc.less(box.field("ymin"), north), pc.greater(box.field("ymax"), south))
    return table.filter(pc.and_(across, along))


def features_of(table, wanted):
    kinds = pa.array([CLASSES[order] for order in wanted])
    table = table.filter(pc.and_(pc.is_in(table["class"], kinds), pc.equal(table["subtype"], "road"))).combine_chunks()
    if not table.num_rows:
        return
    points, counts = overture.line_coordinates(table["geometry"])
    points, counts = simplify(points, counts, TOLERANCE_M)
    units = np.round(points * UNITS).astype(np.int64)
    ends = np.cumsum(counts).tolist()
    rank = {name: index for index, name in enumerate(CLASSES)}
    names = table["names"].combine_chunks().field("primary").to_pylist()
    kinds = table["class"].to_pylist()
    subclasses = table["subclass"].to_pylist()
    surfaces = table["road_surface"].to_pylist() if "road_surface" in table.column_names else None
    flags = bridged(table["road_flags"].combine_chunks())
    rules = one_way_rules(table["access_restrictions"].combine_chunks())
    for row, (end, count, name, kind, subclass) in enumerate(zip(ends, counts.tolist(), names, kinds, subclasses)):
        if count < 2 or subclass in CROSSINGS:
            continue
        order = rank[kind]
        line = units[end - count:end]
        attributes = LINK if subclass == "link" else 0
        if surfaces:
            attributes |= surface_code(surfaces[row]) << SURFACE_SHIFT
        heading = direction_of(rules.get(row))
        if heading:
            attributes |= ONEWAY
            if heading < 0:
                line = line[::-1]
        if row in flags:
            for part, bits in split_by_flags(line, flags[row]):
                yield (order, attributes | bits, name or ""), part
        else:
            yield (order, attributes, name or ""), line


def chains(features):
    keys = [key for key, _ in features]
    lines = [line for _, line in features]
    starts = [(int(line[0, 0]), int(line[0, 1])) for line in lines]
    finishes = [(int(line[-1, 0]), int(line[-1, 1])) for line in lines]
    at_start, at_end = defaultdict(list), defaultdict(list)
    for index, key in enumerate(keys):
        at_start[key, starts[index]].append(index)
        at_end[key, finishes[index]].append(index)
    used = bytearray(len(features))

    def follow(key, point, forward):
        near, far = (at_start, at_end) if forward else (at_end, at_start)
        for index in near.get((key, point), ()):
            if not used[index]:
                used[index] = 1
                return lines[index], finishes[index] if forward else starts[index]
        if not key[1] & ONEWAY:
            for index in far.get((key, point), ()):
                if not used[index]:
                    used[index] = 1
                    return lines[index][::-1], starts[index] if forward else finishes[index]
        return None

    for first, key in enumerate(keys):
        if used[first]:
            continue
        used[first] = 1
        after, before = [], []
        point = finishes[first]
        while found := follow(key, point, True):
            line, point = found
            after.append(line[1:])
        point = starts[first]
        while found := follow(key, point, False):
            line, point = found
            before.append(line[:-1])
        yield key, np.concatenate(before[::-1] + [lines[first]] + after)


def cells_of(units, level):
    size = 180.0 / (1 << level)
    columns = ((units[:, 0] / UNITS + 180.0) / size).astype(np.int64)
    rows = ((90.0 - units[:, 1] / UNITS) / size).astype(np.int64)
    return np.clip(columns, 0, (2 << level) - 1), np.clip(rows, 0, (1 << level) - 1)


def cell_origin(column, row, level):
    size = 180.0 / (1 << level)
    return (round((-180.0 + column * size) * UNITS), round((90.0 - row * size) * UNITS))


def flatten(merged):
    lines = [line for _, line in merged]
    counts = np.array([len(line) for line in lines], np.int64)
    return np.concatenate(lines), counts


def near_records(merged):
    if not merged:
        return {}
    points, counts = flatten(merged)
    columns, rows = cells_of(points, NEAR_CELL_LEVEL)
    codes = columns * (1 << 20) + rows
    ends = np.cumsum(counts)
    begins = ends - counts
    is_start = np.zeros(len(points), bool)
    is_start[1:] = codes[1:] != codes[:-1]
    is_start[begins] = True
    is_start[ends - 1] = False
    starts = np.flatnonzero(is_start)
    owners = np.searchsorted(begins, starts, side="right") - 1
    stops = np.append(starts[1:], len(points))
    stops = np.minimum(stops, ends[owners] - 1)
    sizes = stops - starts + 1
    firsts = np.cumsum(sizes) - sizes
    gathered = points[np.repeat(starts - firsts, sizes) + np.arange(sizes.sum())]
    deltas = np.empty_like(gathered)
    deltas[1:] = gathered[1:] - gathered[:-1]
    size = 180.0 / (1 << NEAR_CELL_LEVEL)
    origins = np.column_stack((
        np.round((-180.0 + columns[starts] * size) * UNITS),
        np.round((90.0 - rows[starts] * size) * UNITS),
    )).astype(np.int64)
    deltas[firsts] = gathered[firsts] - origins
    coded, offsets = codec.varints(codec.zigzag(deltas.ravel()))
    low = offsets[2 * firsts].tolist()
    high = offsets[2 * (firsts + sizes)].tolist()
    heads = [(order, bytes((order, attributes)), name.encode()[:200]) for (order, attributes, name), _ in merged]
    cells = defaultdict(list)
    for owner, column, row, count, first, last in zip(
        owners.tolist(), columns[starts].tolist(), rows[starts].tolist(), sizes.tolist(), low, high
    ):
        order, prefix, text = heads[owner]
        group = "near" if order < MAJOR else "local" if order < KEPT else "minor"
        head = prefix + bytes((len(text),)) + text + codec.varint(count)
        cells[group, column, row, order].append(head + coded[first:last])
    return cells


def chain_lengths(merged):
    points, counts = flatten(merged)
    degrees = points / UNITS
    step = np.diff(degrees, axis=0)
    step[:, 0] *= np.cos(np.radians(degrees[:-1, 1]))
    lengths = np.hypot(step[:, 0], step[:, 1]) * 111.32
    lengths[np.cumsum(counts)[:-1] - 1] = 0.0
    orders = np.repeat([key[0] for key, _ in merged], counts)[:-1]
    totals = np.bincount(orders, lengths, len(CLASSES))
    return {name: float(total) for name, total in zip(CLASSES, totals) if total}


def line_records(merged, layer):
    _, cell_level, step, classes = LINE_LAYERS[layer]
    lines = defaultdict(list)
    for (order, attributes, _), line in merged:
        if order < classes and not attributes & TUNNEL:
            lines[order].append(line)
    cells = defaultdict(list)
    for order, found in lines.items():
        points = np.concatenate(found)
        owner = np.repeat(np.arange(len(found)), [len(line) for line in found])
        snapped = np.floor_divide(points + step // 2, step)
        keep = np.ones(len(points), bool)
        keep[1:] = np.any(snapped[1:] != snapped[:-1], axis=1) | (owner[1:] != owner[:-1])
        snapped, owner = snapped[keep], owner[keep]
        joined = owner[1:] == owner[:-1]
        a, b = snapped[:-1][joined], snapped[1:][joined]
        swap = (a[:, 0] > b[:, 0]) | ((a[:, 0] == b[:, 0]) & (a[:, 1] > b[:, 1]))
        a, b = np.where(swap[:, None], b, a), np.where(swap[:, None], a, b)
        edges = np.unique(np.column_stack((a, b - a)), axis=0)
        if not len(edges):
            continue
        columns, rows = cells_of(edges[:, :2] * step, cell_level)
        codes = columns * (1 << 20) + rows
        ordered = np.argsort(codes, kind="stable")
        edges, codes = edges[ordered], codes[ordered]
        bounds = [0, *(np.flatnonzero(np.diff(codes)) + 1).tolist(), len(codes)]
        for start, end in zip(bounds, bounds[1:]):
            column, row = int(codes[start] >> 20), int(codes[start] & 0xFFFFF)
            part = edges[start:end].copy()
            origin = np.floor_divide(np.array(cell_origin(column, row, cell_level)), step)
            part[:, :2] -= origin
            part[1:, 0] = np.diff(part[:, 0])
            part[0, 0] = edges[start, 0] - origin[0]
            coded, _ = codec.varints(codec.zigzag(part.T.ravel()))
            cells[layer, column, row, order].append(bytes((order,)) + codec.varint(end - start) + coded)
    return cells


def file_of(column, row, file_level, cell_level):
    shift = cell_level - file_level
    mask = (1 << shift) - 1
    return column >> shift, row >> shift, (column & mask) | (row & mask) << shift


def process(path, measure, part, parts, download_threads=32):
    gc.disable()
    started = time.monotonic()

    def stage(name):
        print(f"  {os.path.basename(path)[:10]}.{part} {name} {time.monotonic() - started:.0f}s", flush=True)

    pa.set_io_thread_count(48)
    s3 = overture.storage()
    metadata = pq.read_metadata(path, filesystem=s3)
    wanted = range(len(CLASSES)) if measure else range(KEPT)
    features = []
    with ThreadPoolExecutor(download_threads) as pool:
        count = metadata.num_row_groups
        groups = range(count * part // parts, count * (part + 1) // parts)
        for table in pool.map(lambda group: overture.read_group(s3, path, metadata, group, COLUMNS), groups):
            features.extend(features_of(table, wanted))
    stage("downloaded")
    features.sort(key=lambda feature: feature[0])
    merged = list(chains(features))
    del features
    stage("joined")
    outputs = defaultdict(list)
    measured = defaultdict(int)
    near = near_records(merged)
    for (group, column, row, order), parts in near.items():
        x, y, cell = file_of(column, row, NEAR_FILE_LEVEL, NEAR_CELL_LEVEL)
        outputs[group, x, y, cell].extend(parts)
    for layer, (file_level, cell_level, _, _) in LINE_LAYERS.items():
        for (_, column, row, order), parts in line_records(merged, layer).items():
            x, y, cell = file_of(column, row, file_level, cell_level)
            outputs[layer, x, y, cell].extend(parts)
    files = defaultdict(list)
    for (group, x, y, cell), parts in outputs.items():
        record = codec.record(cell, b"".join(parts))
        if group == "minor":
            continue
        files[group, x, y].append(record)
    if measure:
        for (group, column, row, order), parts in near.items():
            measured[CLASSES[order]] += len(codec.record(0, b"".join(parts)))
    lengths = chain_lengths(merged)
    stage("encoded")
    return {key: b"".join(parts) for key, parts in files.items()}, dict(measured), lengths


def groups_inside(metadata, bounds):
    west, south, east, north = bounds
    order = {metadata.schema.column(index).path: index for index in range(len(metadata.schema))}
    for group in range(metadata.num_row_groups):
        row_group = metadata.row_group(group)
        low = [row_group.column(order[f"bbox.{side}"]).statistics.min for side in ("xmin", "ymin")]
        high = [row_group.column(order[f"bbox.{side}"]).statistics.max for side in ("xmax", "ymax")]
        if low[0] < east and high[0] > west and low[1] < north and high[1] > south:
            yield group


def process_minor(path, group, bounds):
    gc.disable()
    s3 = overture.storage()
    metadata = pq.read_metadata(path, filesystem=s3)
    table = inside(overture.read_group(s3, path, metadata, group, [*COLUMNS, "road_surface", "bbox"]), bounds)
    features = sorted(features_of(table, range(KEPT, len(CLASSES))), key=lambda feature: feature[0])
    merged = list(chains(features))
    outputs = defaultdict(list)
    for (_, column, row, _), parts in near_records(merged).items():
        outputs[file_of(column, row, NEAR_FILE_LEVEL, NEAR_CELL_LEVEL)].extend(parts)
    files = defaultdict(list)
    for (x, y, cell), parts in outputs.items():
        files["minor", x, y].append(codec.record(cell, b"".join(parts)))
    lengths = chain_lengths(merged) if merged else {}
    return {key: b"".join(parts) for key, parts in files.items()}, lengths
