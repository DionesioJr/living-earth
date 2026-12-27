import json
import math
import urllib.parse
import urllib.request
import zlib
from pathlib import Path

LEVEL = 14
TILE_DEGREES = 180 / 2**LEVEL
ORIGIN = (-34.8705, -8.0635)
METRES_EAST, METRES_NORTH = 110_250.0, 110_570.0
MARK = "marco"
SECTIONS = ("floors", "quays", "roses", "bridges", "objects", "edges", "crossings", "wires", "halls")
REPLACED = {kind: "statue" for kind in (
    "drum_figure", "twin_figure", "totem_beads", "totem_bird", "totem_bust", "totem_horns", "totem_woman", "totem_egg",
)} | {"granite_bench": "bench"}
OVERPASS = "https://overpass-api.de/api/interpreter"
QUERY = """[out:json][timeout:90];
(
 way["man_made"="breakwater"](-8.090,-34.880,-8.045,-34.855);
 way["natural"="coastline"](-8.090,-34.880,-8.045,-34.855);
 way["barrier"](-8.068,-34.874,-8.060,-34.868);
 way["leisure"="park"](-8.070,-34.872,-8.060,-34.866);
);
out geom tags;"""


def metres(point) -> tuple[float, float]:
    return (point[0] - ORIGIN[0]) * METRES_EAST, (point[1] - ORIGIN[1]) * METRES_NORTH


def degrees(spot) -> list:
    return [round(ORIGIN[0] + spot[0] / METRES_EAST, 7), round(ORIGIN[1] + spot[1] / METRES_NORTH, 7)]


def tile_of(point: list) -> tuple[int, int]:
    return math.floor((point[0] + 180) / TILE_DEGREES), math.floor((90 - point[1]) / TILE_DEGREES)


def add(a, b, scale=1.0):
    return a[0] + b[0] * scale, a[1] + b[1] * scale


def unit(a, b):
    length = math.dist(a, b) or 1.0
    return (b[0] - a[0]) / length, (b[1] - a[1]) / length


def lerp(a, b, share):
    return a[0] + (b[0] - a[0]) * share, a[1] + (b[1] - a[1]) * share


def restored(item):
    if not isinstance(item, dict) or item.get("src") != MARK:
        return item
    original = REPLACED.get(item.get("kind"))
    if original is None:
        return None
    return {"kind": original, "point": item["point"], "heading": item.get("heading", 0.0)}


def osm_ways(path: Path) -> dict:
    if not path.exists():
        path.parent.mkdir(parents=True, exist_ok=True)
        body = urllib.parse.urlencode({"data": QUERY}).encode()
        request = urllib.request.Request(OVERPASS, body, {"User-Agent": "earth-map-pipeline/1.0"})
        with urllib.request.urlopen(request, timeout=120) as answer:
            path.write_bytes(answer.read())
    elements = json.loads(path.read_text(encoding="utf-8"))["elements"]
    return {e["id"]: [metres((p["lon"], p["lat"])) for p in e["geometry"]]
            for e in elements if e["type"] == "way" and "geometry" in e} | {
        "coast": [[metres((p["lon"], p["lat"])) for p in e["geometry"]]
                  for e in elements if e.get("tags", {}).get("natural") == "coastline"]}


class Tiles:
    def __init__(self, folder: Path):
        self.folder = folder
        self.content = {}
        for path in folder.glob("*/*.bin"):
            found = json.loads(zlib.decompress(path.read_bytes()))
            tile = self.empty()
            for section, items in found.items():
                tile[section] = [kept for kept in map(restored, items) if kept is not None]
            self.content[(int(path.parent.name), int(path.stem))] = tile

    @staticmethod
    def empty() -> dict:
        return {section: [] for section in SECTIONS}

    def tile(self, point: list) -> dict:
        return self.content.setdefault(tile_of(point), self.empty())

    def every(self, section: str):
        for content in self.content.values():
            yield from content[section]

    def remove(self, section: str, unwanted) -> list:
        removed = []
        for content in self.content.values():
            removed += [item for item in content[section] if unwanted(item)]
            content[section] = [item for item in content[section] if not unwanted(item)]
        return removed

    def floor(self, kind: str, ring: list, order: int = 0) -> None:
        points = [degrees(spot) for spot in ring]
        self.tile(points[0])["floors"].append({"kind": kind, "order": order, "rings": [points], "src": MARK})

    def edge(self, kind: str, first, second) -> None:
        line = [degrees(first), degrees(second)]
        self.tile(line[0])["edges"].append({"kind": kind, "line": line, "src": MARK})

    def thing(self, kind: str, spot, heading: float = 0.0, raise_m: float = 0.0, **extra) -> None:
        point = degrees(spot)
        item = {"kind": kind, "point": point, "heading": round(heading % 360, 1), "src": MARK, **extra}
        if raise_m:
            item["raise_m"] = round(raise_m, 2)
        self.tile(point)["objects"].append(item)

    def write(self) -> None:
        for (x, y), content in self.content.items():
            path = self.folder / str(x) / f"{y}.bin"
            path.parent.mkdir(parents=True, exist_ok=True)
            packed = json.dumps(content, ensure_ascii=False, separators=(",", ":")).encode()
            path.write_bytes(zlib.compress(packed, 9))
