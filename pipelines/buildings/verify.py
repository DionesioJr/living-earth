# /// script
# requires-python = ">=3.11"
# dependencies = ["duckdb>=1.4", "numpy>=2", "shapely>=2.1"]
# ///
import argparse
import json
import math
import zlib
from collections import Counter

import shapely
from shapely import Polygon, STRtree

from build import DECIMALS, part_id, polygons_of
from regions import CITY_SURVEYS, REGIONS, city_path, output_path, overture_path
from sources import dataset_of, read_city, read_overture

TILE_DEGREES = 180 / 2**14
METRES_PER_DEGREE = 111_195
ROUNDING_DEGREES = 10**-DECIMALS
CITY_DATASET = "Prefeitura do Recife"
RADIUS_METRES = 500
AREAS = {
    "recife": {
        "Centro (Santo Antônio)": (-34.8790, -8.0645),
        "Olinda (cidade alta)": (-34.8553, -8.0139),
        "Boa Viagem": (-34.8975, -8.1210),
    },
    "fernando_de_noronha": {"Vila dos Remédios": (-32.4132, -3.8403)},
}
LANDMARKS = {
    "recife": {
        "Marco Zero": (-34.8711, -8.0631),
        "Aeroporto do Recife": (-34.9236, -8.1264),
        "Arena de Pernambuco": (-35.0080, -8.0405),
        "Torres do Cais de Santa Rita": (-34.8767, -8.0716),
    },
    "fernando_de_noronha": {"Aeroporto de Noronha": (-32.4233, -3.8549)},
}


def square_km(polygon: Polygon) -> float:
    return polygon.area * METRES_PER_DEGREE**2 * math.cos(math.radians(polygon.centroid.y)) / 1e6


def metres(point, target: tuple[float, float]) -> float:
    scale = math.cos(math.radians(target[1]))
    return math.hypot((point.x - target[0]) * scale, point.y - target[1]) * METRES_PER_DEGREE


def is_inside_tile(point, x: int, y: int) -> bool:
    west, north = x * TILE_DEGREES - 180, 90 - y * TILE_DEGREES
    return (
        -ROUNDING_DEGREES <= point.x - west <= TILE_DEGREES + ROUNDING_DEGREES
        and -ROUNDING_DEGREES <= north - point.y <= TILE_DEGREES + ROUNDING_DEGREES
    )


def covered_share(tree: STRtree, polygon: shapely.Geometry) -> float:
    matches = tree.query(polygon, predicate="intersects")
    return shapely.area(shapely.intersection(polygon, tree.geometries.take(matches))).sum() / polygon.area


class Published:
    def __init__(self, region: str):
        output = output_path(region)
        self.metadata = json.loads((output / "metadata.json").read_text())
        self.failures = Counter()
        self.areas = Counter()
        self.ids = set()
        self.heights = {}
        self.city = []
        self.near = {name: [] for name in LANDMARKS.get(region, {})}
        self.around = {name: [0, 0, 0.0] for name in AREAS.get(region, {})}
        self.tallest = []
        self.tiles = self.size = 0
        for path in output.glob("*/*.bin"):
            content = path.read_bytes()
            self.size += len(content)
            self.tiles += 1
            buildings = json.loads(zlib.decompress(content))["buildings"]
            self.failures["blocos vazios"] += not buildings
            for building in buildings:
                self.add(building, int(path.parent.name), int(path.stem), region)

    def add(self, building: dict, x: int, y: int, region: str) -> None:
        rings = building["rings"]
        self.failures["anéis abertos ou curtos"] += any(len(ring) < 4 or ring[0] != ring[-1] for ring in rings)
        polygon = Polygon(rings[0], rings[1:])
        self.failures["polígonos inválidos"] += not polygon.is_valid
        center = polygon.centroid
        self.failures["prédios no bloco errado"] += not is_inside_tile(center, x, y)
        identifier = building["id"]
        self.failures["ids repetidos"] += identifier in self.ids
        self.ids.add(identifier)
        height = building["height"]
        self.failures["altura sem origem"] += (height is None) != (building["height_source"] is None)
        is_city = identifier.startswith("recife:")
        area = square_km(polygon)
        self.areas["city" if is_city else "overture"] += area
        if is_city:
            self.city.append(polygon)
        if height:
            self.heights[identifier] = building["height_source"]
            if height > 90:
                self.tallest.append((height, building["name"], round(center.x, 4), round(center.y, 4)))
        for name, target in LANDMARKS.get(region, {}).items():
            distance = metres(center, target)
            if distance < 250:
                self.near[name].append((distance, area, height, building["name"], building["floors"]))
        for name, target in AREAS.get(region, {}).items():
            if metres(center, target) < RADIUS_METRES:
                totals = self.around[name]
                totals[0] += 1
                totals[1] += height is not None
                totals[2] += area


class Sources:
    def __init__(self, region: str, published: Published):
        west, south, east, north = REGIONS[region]
        self.counts = Counter()
        self.areas = Counter()
        self.published = Counter()
        self.heights = Counter()
        self.removed = self.unexplained = self.overlapping = self.parts_expected = 0
        tree = STRtree(published.city) if published.city else None
        if region in CITY_SURVEYS:
            self.read_city(region, published)
        for rows in read_overture(overture_path(region)):
            for row in rows:
                geometry = shapely.from_wkb(row["geometry"])
                center = geometry.centroid
                if not (west <= center.x <= east and south <= center.y <= north):
                    continue
                dataset = dataset_of(row["sources"], "")
                self.counts[dataset] += 1
                self.areas["overture"] += square_km(geometry)
                is_published = row["id"] in published.ids
                if is_published:
                    self.published[dataset] += 1
                    self.heights[dataset, published.heights.get(row["id"])] += 1
                covered = 0.0
                if tree is not None and geometry.is_valid:
                    covered = covered_share(tree, geometry)
                if is_published:
                    self.overlapping += covered > 0.21 and any(
                        part_id(row["id"], index) in published.ids and covered_share(tree, part) > 0.21
                        for index, part in enumerate(polygons_of(geometry))
                    )
                elif tree is not None and (covered > 0.19 or len(tree.query(geometry, predicate="intersects"))):
                    self.removed += 1
                else:
                    self.unexplained += 1

    def read_city(self, region: str, published: Published) -> None:
        west, south, east, north = REGIONS[region]
        for properties, parts in read_city(city_path(region)):
            for rings in parts:
                polygon = Polygon([point[:2] for point in rings[0]], [[p[:2] for p in ring] for ring in rings[1:]])
                center = polygon.centroid
                if west <= center.x <= east and south <= center.y <= north:
                    self.counts[CITY_DATASET] += 1
                    self.areas["city"] += square_km(polygon)
        for identifier in published.ids:
            if identifier.startswith("recife:"):
                self.published[CITY_DATASET] += 1
                self.heights[CITY_DATASET, published.heights.get(identifier)] += 1


def verify(region: str) -> bool:
    published = Published(region)
    sources = Sources(region, published)
    total = len(published.ids)
    print(f"{region}: {total} edificações em {published.tiles} blocos, {published.size / 1e6:.2f} MB")
    print(f"{'fonte':<24}{'na fonte':>10}{'publicadas':>12}{'com altura':>12}{'fração':>9}  origem da altura")
    for dataset, count in sources.counts.most_common():
        kept = sources.published[dataset]
        by_origin = {origin: n for (name, origin), n in sources.heights.items() if name == dataset and origin}
        with_height = sum(by_origin.values())
        share = with_height / kept if kept else 0
        print(f"{dataset:<24}{count:>10}{kept:>12}{with_height:>12}{share:>9.2%}  {by_origin}")
    print(f"Total com altura: {len(published.heights)} ({len(published.heights) / total:.2%})")
    for name in ("city", "overture"):
        print(f"Área {name}: fonte {sources.areas[name]:.3f} km2, publicada {published.areas[name]:.3f} km2")
    print(f"Overture removidas por sobrepor a prefeitura: {sources.removed}")
    for name, (count, tall, area) in published.around.items():
        share = area / (math.pi * (RADIUS_METRES / 1000) ** 2)
        print(f"{name}, raio {RADIUS_METRES} m: {count} edificações, {tall} com altura, {share:.1%} do solo coberto")
    for name, found in published.near.items():
        print(f"{name}: {len(found)} edificações a menos de 250 m", end="")
        if found:
            distance, area, height, label, floors = min(found, key=lambda item: item[0])
            print(f", a mais próxima a {distance:.0f} m")
            for distance, area, height, label, floors in sorted(found, key=lambda item: -item[1])[:3]:
                print(f"    {distance:.0f} m, {area * 1e6:.0f} m2, altura {height}, andares {floors}, nome {label}")
            named = sorted({item[3] for item in found if item[3]})
            print(f"    nomes: {named[:12]}")
            print(f"    maior altura: {max((item[2] or 0) for item in found)}")
        else:
            print()
    print(f"Acima de 90 m: {len(published.tallest)}")
    for item in sorted(published.tallest, key=lambda item: -item[0])[:6]:
        print(f"    {item}")
    checks = dict(published.failures) | {
        "contagem divergente do metadata": abs(total - published.metadata["count"]),
        "Overture ausentes sem explicação": sources.unexplained,
        "Overture publicadas sobre a prefeitura": sources.overlapping,
    }
    failures = {name: count for name, count in checks.items() if count}
    print(f"Falhas: {failures or 'nenhuma'}", flush=True)
    return not failures


def main() -> None:
    parser = argparse.ArgumentParser(description="Verifica os blocos de edificações publicados.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    if not verify(parser.parse_args().region):
        raise SystemExit("Verificação com falhas.")


if __name__ == "__main__":
    main()
