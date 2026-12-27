# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2"]
# ///
import argparse
import json
from collections import Counter
from itertools import chain

from crossings import build_crossings
from geometry import Projection
from lamp_posts import SAME_SPOT_M, place_posts
from obstacles import Buildings, Obstacles, Spots
from posts import read_posts
from regions import DATA, REGIONS, detail_frame, source_folder
from roadside import roadside_objects
from shapely.geometry import box
from street_index import StreetIndex, read_streets

CITY_BOUNDS = (-35.02, -8.16, -34.85, -7.92)
POST_PARTS = 3
STEPS = (*(f"posts{number}" for number in range(POST_PARTS)), "roadside", "join")


class City:
    def __init__(self, region: str, source, projection):
        folder = DATA / "regions" / region
        self.source, self.projection = source, projection
        bounds = detail_frame(region, CITY_BOUNDS)
        self.index = StreetIndex(read_streets(folder / "streets", bounds, projection))
        self.buildings = Buildings(folder / "buildings", projection)
        self.frame = box(*projection.metres(*bounds[:2]), *projection.metres(*bounds[2:]))
        self.elements = json.loads((source / "osm_furniture.json").read_text(encoding="utf-8"))["elements"]
        self.nodes = [element for element in self.elements if element["type"] == "node"]
        self.crossings, self.unplaced = build_crossings(self.nodes, projection, self.frame, self.index)


def lamps_of(city: City, part: slice) -> dict:
    doors = [city.projection.metres(node["lon"], node["lat"]) for node in city.nodes
             if node.get("tags", {}).get("barrier") == "gate" or "entrance" in node.get("tags", {})]
    obstacles = Obstacles(city.index, city.buildings, [crossing["point"] for crossing in city.crossings], doors)
    posts = read_posts(city.source / "lighting.csv", city.projection)
    members, loose, wires, result = place_posts(posts, city.index, obstacles, part)
    if part.start == 0:
        result["lamps_in_source"] = len(posts)
    objects = [{"kind": post.kind, "point": post.final, "heading": post.heading}
               for post in [member.post for member in members] + loose]
    return {"objects": objects, "wires": wires, "report": result}


def rest_of(city: City) -> dict:
    result = Counter(crossings_off_street=city.unplaced)
    objects = roadside_objects(city.elements, city.source, city.projection, city.frame, city.index,
                               city.buildings, result)
    return {"objects": objects, "crossings": city.crossings, "report": result}


def stored_at(source):
    return source / "street_furniture.json"


def part_at(source, step: str):
    return source / f"street_furniture_{step}.json"


def joined(lamps: list, rest: dict) -> dict:
    result = Counter(rest["report"])
    objects, kept = [], []
    taken = Spots([])
    for part in lamps:
        result.update(part["report"])
        fresh = [item for item in part["objects"] if not taken.within(item["point"], SAME_SPOT_M)]
        result["merged_across_parts"] += len(part["objects"]) - len(fresh)
        for item in fresh:
            taken.add(item["point"])
        objects += fresh
    ends = {tuple(item["point"]) for item in objects}
    for first, second in chain.from_iterable(part["wires"] for part in lamps):
        if tuple(first) in ends and tuple(second) in ends:
            kept.append((first, second))
    return {"objects": objects + rest["objects"], "crossings": rest["crossings"], "wires": kept, "report": result}


def main() -> None:
    parser = argparse.ArgumentParser(description="Calcula postes, fios, faixas e mobiliário de rua.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--step", choices=STEPS, required=True)
    options = parser.parse_args()
    source = source_folder(options.region)
    if options.step == "join":
        parts = [json.loads(part_at(source, step).read_text(encoding="utf-8")) for step in STEPS[:-1]]
        found = joined(parts[:POST_PARTS], parts[-1])
        stored_at(source).write_text(json.dumps(found, ensure_ascii=False), encoding="utf-8")
        for step in STEPS[:-1]:
            part_at(source, step).unlink()
    else:
        city = City(options.region, source, Projection(REGIONS[options.region]))
        number = STEPS.index(options.step)
        found = rest_of(city) if options.step == "roadside" else lamps_of(city, slice(number, None, POST_PARTS))
        part_at(source, options.step).write_text(json.dumps(found, ensure_ascii=False), encoding="utf-8")
    print(f"{options.step}:", dict(sorted(found["report"].items())))


if __name__ == "__main__":
    main()
