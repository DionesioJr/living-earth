import json
import math
import zlib
from pathlib import Path

from shapely.geometry import Point, Polygon

LEVEL = 14
BENCH_SPACING_M = 9.0
BENCH_INSET_M = 1.6
TREE = 1


def tile_of(point: list) -> tuple[int, int]:
    size = 180 / 2**LEVEL
    return int((point[0] + 180) // size), int((90 - point[1]) // size)


class Frame:
    def __init__(self, longitude: float, latitude: float):
        self.origin = longitude, latitude
        self.scale = 111_320 * math.cos(math.radians(latitude))

    def metres(self, point: list) -> tuple[float, float]:
        return (point[0] - self.origin[0]) * self.scale, (point[1] - self.origin[1]) * 110_574

    def degrees(self, point) -> list:
        return [round(self.origin[0] + point[0] / self.scale, 7), round(self.origin[1] + point[1] / 110_574, 7)]


def benches(frame: Frame, outline: list, keep_out: Polygon) -> list:
    square = Polygon([frame.metres(point) for point in outline])
    ring = square.buffer(-BENCH_INSET_M).exterior
    if ring is None:
        return []
    found = []
    for index in range(int(ring.length // BENCH_SPACING_M)):
        spot = ring.interpolate((index + 0.5) * BENCH_SPACING_M)
        if keep_out.contains(Point(spot.x, spot.y)):
            continue
        middle = square.centroid
        heading = round(math.degrees(math.atan2(middle.x - spot.x, middle.y - spot.y)) % 360, 1)
        found.append({"kind": "bench", "point": frame.degrees((spot.x, spot.y)), "heading": heading})
    return found


def outlines(source: Path, way: int) -> list:
    for element in json.loads(source.read_text(encoding="utf-8"))["elements"]:
        if element["type"] == "way" and element["id"] == way:
            return [[point["lon"], point["lat"]] for point in element["geometry"]]
    raise SystemExit(f"praça {way} não encontrada nos dados do OpenStreetMap")


def publish(folder: Path, objects: list, floors: list, note: str) -> None:
    metadata_path = folder / "metadata.json"
    metadata = json.loads(metadata_path.read_text(encoding="utf-8"))
    if note in metadata.get("illustrative", []):
        print("a praça já tinha os acréscimos")
        return
    added = {}
    for item in objects:
        added.setdefault(tile_of(item["point"]), ([], []))[0].append(item)
    for item in floors:
        added.setdefault(tile_of(item["rings"][0][0]), ([], []))[1].append(item)
    for (x, y), (new_objects, new_floors) in added.items():
        path = folder / str(x) / f"{y}.bin"
        if not path.exists():
            raise SystemExit(f"bloco {x}/{y} ausente em {folder}")
        tile = json.loads(zlib.decompress(path.read_bytes()))
        tile["objects"] += new_objects
        tile["floors"] += new_floors
        path.write_bytes(zlib.compress(json.dumps(tile, separators=(",", ":")).encode(), 6))
    metadata.setdefault("illustrative", []).append(note)
    path = metadata_path.with_name("metadata.json.tmp")
    path.write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    path.replace(metadata_path)
    print(f"{len(objects)} objetos e {len(floors)} pisos acrescentados")


def edit_vegetation(folder: Path, longitude: float, latitude: float, reach_m: float, judge, note: str) -> None:
    metadata_path = folder / "metadata.json"
    metadata = json.loads(metadata_path.read_text(encoding="utf-8"))
    if note in metadata.get("edited_crowns", []):
        print("a vegetação já tinha o ajuste")
        return
    cells = metadata["tile_cells"]
    size = 180 / 2 ** metadata["level"]
    scale = 111_320 * math.cos(math.radians(latitude))
    centre = tile_of([longitude, latitude])
    changed = 0
    for x in range(centre[0] - 1, centre[0] + 2):
        for y in range(centre[1] - 1, centre[1] + 2):
            path = folder / str(x) / f"{y}.bin"
            if not path.exists():
                continue
            planes = bytearray(zlib.decompress(path.read_bytes()))
            for row in range(cells):
                north = (90 - (y + (row + 0.5) / cells) * size - latitude) * 110_574
                if abs(north) > reach_m:
                    continue
                for column in range(cells):
                    east = ((x + (column + 0.5) / cells) * size - 180 - longitude) * scale
                    if math.hypot(east, north) > reach_m:
                        continue
                    at, height_at = row * cells + column, cells * cells + row * cells + column
                    before = planes[at], planes[height_at]
                    planes[at], planes[height_at] = judge(east, north, *before)
                    changed += (planes[at], planes[height_at]) != before
                    if planes[at] != TREE:
                        planes[2 * cells * cells + at] = 0
            path.write_bytes(zlib.compress(bytes(planes), 9))
    recount(folder, metadata)
    metadata.setdefault("edited_crowns", []).append(note)
    path = metadata_path.with_name("metadata.json.tmp")
    path.write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    path.replace(metadata_path)
    print(f"{changed} células de vegetação ajustadas")


def recount(folder: Path, metadata: dict) -> None:
    cells = metadata["tile_cells"] ** 2
    kinds = dict.fromkeys(metadata["cells"], 0)
    sources = dict.fromkeys(metadata["cells_by_height_source"], 0)
    for path in folder.glob("*/*.bin"):
        planes = zlib.decompress(path.read_bytes())
        for name in kinds:
            kinds[name] += planes[:cells].count(metadata["kinds"][name])
        for name in sources:
            sources[name] += planes[2 * cells:].count(metadata["height_sources"][name])
    metadata["cells"], metadata["cells_by_height_source"] = kinds, sources


def open_front(heading: float, near_m: float, far_m: float, half_width_m: float, tallest_m: int):
    sine, cosine = math.sin(math.radians(heading)), math.cos(math.radians(heading))

    def judge(east: float, north: float, kind: int, height: int) -> tuple[int, int]:
        along, aside = east * sine + north * cosine, east * cosine - north * sine
        if kind in (1, 4) and near_m <= along <= far_m and abs(aside) <= half_width_m:
            return 0, 0
        return kind, min(height, tallest_m) if kind == 1 else height

    return judge
