# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2"]
# ///
import pickle
import sys
import time

import build
from regions import source_folder
from shapely import STRtree
from shapely.ops import unary_union

CITY = "rio_de_janeiro"
KEPT = ("land_cover", "build_floors", "stone_floors", "walk_floors", "rail_floors", "build_bridges",
        "build_quays", "painted_kerbs", "build_objects", "stairs_of")
STARTED = time.monotonic()


def remembered(name: str, function):
    calls = []

    def wrapper(*arguments):
        path = source_folder(CITY) / f"step_{name}_{len(calls)}.pickle"
        calls.append(path)
        if path.exists():
            return pickle.loads(path.read_bytes())
        print(f"{name} começa em {time.monotonic() - STARTED:.0f} s", flush=True)
        found = function(*arguments)
        partial = path.with_suffix(".tmp")
        partial.write_bytes(pickle.dumps(found, pickle.HIGHEST_PROTOCOL))
        partial.replace(path)
        print(f"{name} pronto em {time.monotonic() - STARTED:.0f} s. Faltam passos", flush=True)
        return found

    return wrapper


def main() -> None:
    for name in KEPT:
        setattr(build, name, remembered(name, getattr(build, name)))
    original = build.add_squares

    def squares(tiles, counts, *arguments):
        path = source_folder(CITY) / "step_squares.pickle"
        if path.exists():
            floors, edges, added, found = pickle.loads(path.read_bytes())
        else:
            print(f"praças começam em {time.monotonic() - STARTED:.0f} s", flush=True)
            fresh = build.defaultdict(lambda: {"floors": [], "edges": []})
            added = build.Counter()
            found = original(fresh, added, *arguments)
            floors = {tile: content["floors"] for tile, content in fresh.items()}
            edges = {tile: content["edges"] for tile, content in fresh.items()}
            path.write_bytes(pickle.dumps((floors, edges, added, found), pickle.HIGHEST_PROTOCOL))
            print(f"praças prontas em {time.monotonic() - STARTED:.0f} s. Faltam passos", flush=True)
        for tile, items in floors.items():
            tiles[tile]["floors"] += items
        for tile, items in edges.items():
            tiles[tile].setdefault("edges", []).extend(items)
        counts.update(added)
        return found

    build.add_squares = squares
    calls = []

    def floor(tiles, counts, projection, kind, order, area, roads):
        if area.is_empty:
            return
        number = len(calls)
        calls.append(kind)
        pieces = list(build.polygons_of(area))
        index = STRtree(pieces)
        for tile in build.tiles_over(area, projection):
            path = source_folder(CITY) / f"step_floor_{number}_{tile[0]}_{tile[1]}.pickle"
            if path.exists():
                found = pickle.loads(path.read_bytes())
            else:
                frame = build.tile_box(tile, projection)
                near = [pieces[position].intersection(frame) for position in index.query(frame)]
                found = []
                for polygon in build.polygons_of(roads.cut(kind, unary_union(near))) if near else ():
                    if polygon.area < build.SMALLEST_AREA_M2 and kind not in build.THIN_KINDS:
                        continue
                    polygon = polygon.simplify(0.02 if kind in build.THIN_KINDS else 0.15)
                    if polygon.geom_type == "Polygon" and not polygon.is_empty:
                        found.append({"kind": kind, "order": order, "rings": build.rings_of(polygon, projection)})
                path.write_bytes(pickle.dumps(found, pickle.HIGHEST_PROTOCOL))
                print(f"piso {number} {kind} bloco {tile} em {time.monotonic() - STARTED:.0f} s. Faltam passos", flush=True)
            tiles[tile]["floors"] += found
            counts[kind] += len(found)

    build.add_floor = floor
    sys.argv = [sys.argv[0], "--region", CITY]
    build.main()
    for path in source_folder(CITY).glob("step_*.pickle"):
        path.unlink()


if __name__ == "__main__":
    main()
