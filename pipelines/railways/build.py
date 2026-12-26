# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "shapely>=2.1"]
# ///
import argparse
import json
import math
import os
import shutil
import zlib
from collections import Counter, defaultdict
from pathlib import Path

import numpy
from shapely.ops import unary_union

import lineside
import stations as station_parts
from network import OPERATIONAL, Plane, Roads, mark_crossings, raise_tracks, read_tracks
from places import TrackIndex
from sources import REGIONS, ROOT, is_in_the_pavement, output_path, read_source

LEVEL = 14
TILE_DEGREES = 180 / 2**LEVEL
HOUSE_HEIGHT_M = 4.0
BUILDINGS = Path(os.environ.get("EARTH_DATA") or ROOT / "data") / "regions"
PHOTOS = {
    "recife": " Estações desenhadas olhando fotos do Wikimedia Commons de Metrorec (CC BY-SA 4.0), "
    "Jcornelius (CC BY 4.0) e Belenos Govannon (CC BY 2.5).",
}


def tile_of(place: list) -> tuple[int, int]:
    return math.floor((place[0] + 180) / TILE_DEGREES), math.floor((90 - place[1]) / TILE_DEGREES)


class Tiles:
    def __init__(self, bounds: tuple[float, float, float, float]):
        self.bounds = bounds
        self.tiles = defaultdict(lambda: defaultdict(list))
        self.counts = Counter()

    def add(self, key: str, home: list, item: dict) -> None:
        west, south, east, north = self.bounds
        if not (west <= home[0] <= east and south <= home[1] <= north):
            return
        self.tiles[tile_of(home)][key].append(item)
        self.counts[key] += 1

    def write(self, output: Path, plane: Plane) -> None:
        for (x, y), content in self.tiles.items():
            spans, known = [], {}

            def indexed(value):
                if isinstance(value, list) and len(value) == 5 and (value[3] is None or isinstance(value[3], tuple)):
                    span = value[3]
                    if span is None:
                        return [*value[:3], -1, value[4]]
                    if span not in known:
                        known[span] = len(spans)
                        spans.append([*plane.degrees(span[0]), *plane.degrees(span[1])])
                    return [*value[:3], known[span], value[4]]
                if isinstance(value, list):
                    return [indexed(item) for item in value]
                if isinstance(value, dict):
                    return {key: indexed(item) for key, item in value.items()}
                return value

            body = indexed(dict(content))
            body["spans"] = spans
            (output / str(x)).mkdir(parents=True, exist_ok=True)
            raw = json.dumps(body, separators=(",", ":")).encode()
            (output / str(x) / f"{y}.bin").write_bytes(zlib.compress(raw, 9))


def add_tracks(tiles: Tiles, region: str, tracks: list, index: TrackIndex) -> None:
    for track in tracks:
        if track.tunnel:
            continue
        beds = []
        for point_index in range(len(track.points) - 1):
            crossed = track.crossing[point_index] or track.crossing[point_index + 1]
            beds.append("deck" if track.elevated else "crossing" if crossed else "ballast")
        places = [index.place(p, float(track.lift[i]), track.span) for i, p in enumerate(track.points)]
        kind = "rail" if track.kind == "narrow_gauge" else track.kind
        if kind == "disused":
            beds = ["pavement" if is_in_the_pavement(region, places[i]) else bed for i, bed in enumerate(beds)]
        start = 0
        for point_index in range(1, len(beds) + 1):
            done = point_index == len(beds)
            if not done and beds[point_index] == beds[start] and tile_of(places[point_index]) == tile_of(places[start]):
                continue
            if beds[start] != "pavement":
                tiles.add("tracks", places[start], {
                    "kind": kind,
                    "gauge": track.gauge,
                    "power": track.power,
                    "bed": beds[start],
                    "points": places[start: point_index + 1],
                })
            start = point_index


def ring_of(shape, index: TrackIndex) -> list:
    return [index.place(numpy.array(p)) for p in shape.exterior.coords[:-1]]


def add_stations(tiles: Tiles, region: str, elements: list, plane: Plane, tracks: list, index: TrackIndex):
    found = station_parts.read_stations(elements, plane, index)
    clearance = unary_union([
        t.line.buffer(station_parts.TRACK_CLEARANCE_M) for t in tracks if not t.tunnel and t.kind in OPERATIONAL
    ])
    platforms = [(p, False) for p in station_parts.mapped_platforms(elements, plane, index, clearance)]
    report = []
    for station in found:
        near = [p for p, _ in platforms if p.distance(station_parts.Point(station["point"])) < 120]
        if not near:
            made = station_parts.illustrative_platforms(station, tracks, index, clearance)
            platforms += [(p, True) for p in made]
        report.append({"name": station["name"], "point": plane.degrees(station["point"]), "kind": station["kind"],
                       "platforms": "mapped" if near else "illustrative"})
    shapes = [p for p, _ in platforms]
    buildings = station_parts.nearby_buildings(
        BUILDINGS / region / "buildings", plane, [s["point"] for s in found]) if found else []
    replaced = station_parts.covering_buildings(buildings, shapes, clearance)
    replaced_ids = {b["id"] for b in replaced}
    for shape, illustrative in platforms:
        ring = ring_of(shape, index)
        kind = index.owner[index.nearest(shape.centroid.coords[0])].kind
        height = station_parts.PLATFORM_HEIGHT_M.get(kind, 1.1)
        edges = [[index.place(a), index.place(b)] for a, b in station_parts.platform_edges(shape, index)]
        tiles.add("platforms", ring[0], {"ring": ring, "height": height, "edges": edges,
                                         "illustrative": illustrative})
        roof, posts = station_parts.roof_of(shape)
        if roof is not None:
            outline = ring_of(roof, index)
            tiles.add("roofs", ring[0], {"ring": outline, "height": height + station_parts.ROOF_CLEARANCE_M,
                                         "floor": height, "posts": [index.place(p) for p in posts]})
    kept = [b for b in buildings if b["id"] not in replaced_ids]
    entrances = [plane.metres([e])[0] for e in elements
                 if e["type"] == "node" and e.get("tags", {}).get("railway") == "subway_entrance"]
    for station in found:
        near = [p for p in shapes if p.distance(station_parts.Point(station["point"])) < 120]
        served = any(b["shape"].distance(p) < 30 and b["kind"] in station_parts.SHED_KINDS
                     for b in kept for p in near)
        if served:
            continue
        house = station_parts.access_house(station, near, entrances, index, clearance)
        if house is not None:
            ring = [index.place(numpy.array(p), 0.0, None) for p in house.exterior.coords[:-1]]
            tiles.add("houses", ring[0], {"ring": ring, "height": HOUSE_HEIGHT_M})
    return report, sorted(replaced_ids), shapes


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera metrô e ferrovias de uma região.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    elements, timestamp = read_source(region)
    plane = Plane(REGIONS[region])
    tracks, assumed = read_tracks(elements, plane)
    roads = Roads(elements, plane)
    crossings = mark_crossings(tracks, roads)
    raise_tracks(tracks, roads, crossings)
    index = TrackIndex(tracks, plane) if any(not t.tunnel for t in tracks) else None
    tiles, report, replaced = Tiles(REGIONS[region]), [], []
    if index:
        add_tracks(tiles, region, tracks, index)
        report, replaced, platforms = add_stations(tiles, region, elements, plane, tracks, index)
        for mast in lineside.masts(tracks, index):
            tiles.add("masts", mast["place"], mast)
        for pier in lineside.piers(tracks, roads, index):
            tiles.add("piers", pier["place"], pier)
        for portal in lineside.portals(tracks, index):
            tiles.add("portals", portal["place"], portal)
        mapped = lineside.mapped_walls(elements, plane, tracks, platforms)
        made = lineside.illustrative_walls(tracks, roads, mapped, platforms)
        for kind, height, illustrative, line in mapped + made:
            start = 0
            places = [index.place(p) for p in line]
            for at in range(1, len(places)):
                if at == len(places) - 1 or tile_of(places[at]) != tile_of(places[start]):
                    tiles.add("walls", places[start], {
                        "kind": kind, "height": height, "illustrative": illustrative,
                        "points": places[start: at + 1],
                    })
                    start = at

    output = output_path(region)
    partial = output.with_name(output.name + ".partial")
    shutil.rmtree(partial, ignore_errors=True)
    partial.mkdir(parents=True)
    tiles.write(partial, plane)
    lengths = Counter()
    for track in tracks:
        lengths[f"{track.kind}{' tunnel' if track.tunnel else ' elevated' if track.elevated else ''}"] += (
            track.line.length / 1000)
        if track.power:
            lengths[f"electrified {track.power}"] += track.line.length / 1000
    metadata = {
        "source": "OpenStreetMap (Overpass API); contornos de estação conferidos com os prédios da região",
        "attribution": f"© colaboradores do OpenStreetMap (ODbL).{PHOTOS.get(region, '')}",
        "license": "ODbL-1.0",
        "data_timestamp": timestamp,
        "level": LEVEL,
        "encoding": "zlib-json",
        "bounds": REGIONS[region],
        "counts": dict(tiles.counts),
        "kilometres": {key: round(value, 2) for key, value in sorted(lengths.items())},
        "assumed_gauges": assumed,
        "level_crossings": sum(not foot for _, foot, _ in crossings),
        "pedestrian_crossings": sum(foot for _, foot, _ in crossings),
        "stations": report,
        "replaced_buildings": replaced,
    }
    (partial / "metadata.json").write_text(json.dumps(metadata, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    shutil.rmtree(output, ignore_errors=True)
    partial.rename(output)
    print(region, dict(tiles.counts), metadata["kilometres"], flush=True)
    print(f"estações: {len(report)}, ilustrativas: {[s['name'] for s in report if s['platforms'] == 'illustrative']}")
    print(f"prédios substituídos: {len(replaced)}, bitolas assumidas: {assumed}")


if __name__ == "__main__":
    main()
