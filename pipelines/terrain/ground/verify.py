# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4", "scipy>=1.14"]
# ///
import json
import math
import urllib.parse
import urllib.request
from dataclasses import replace
from importlib.util import module_from_spec, spec_from_file_location

import numpy as np
from scipy.ndimage import map_coordinates
from scipy.spatial import cKDTree

from build import (
    LAND,
    LONGITUDE_SCALE,
    MAX_LEVEL,
    METERS_PER_DEGREE,
    MIN_LEVEL,
    NODE_DEGREES,
    OUTPUT,
    REGIONAL_BUILD,
    SURFACE,
    TILE_CELLS,
    WATER,
    city_weight,
    read_nodes,
    read_tile,
    regional,
    window_nodes,
)
from false_hills import LARGE_AREA_M2, listed_cells, read_region, region_nodes, without_lowering
from ground_sources import read_building_ground

IBGE = "https://geoservicos.ibge.gov.br/geoserver/wfs"
CITY_SERVICES = "https://esigportal2.recife.pe.gov.br/arcgis/rest/services"
CITY_MARKS = f"{CITY_SERVICES}/inde_bases/MapServer/0/query"
CONTOURS = f"{CITY_SERVICES}/Planejamento/BASES_CURVANIVEL/MapServer/0/query"
CONTOUR_SAMPLES = {
    "Centro": (-34.888, -8.071, -34.868, -8.055),
    "Morros da Zona Norte": (-34.930, -8.020, -34.910, -8.005),
    "Boa Viagem e Pina": (-34.915, -8.130, -34.895, -8.115),
    "Várzea e matas": (-34.965, -8.050, -34.945, -8.035),
}
GEOID_UNDULATION = 5.73
BUILT_RADIUS = 40
HILL_HEIGHT, HILL_SOUTH = 15, -8.045
STRUCTURE_HEIGHT = 3


def load_regional_check():
    import sys

    own_build = sys.modules["build"]
    sys.modules["build"] = regional
    specification = spec_from_file_location("regional_verify", REGIONAL_BUILD.with_name("verify.py"))
    module = module_from_spec(specification)
    specification.loader.exec_module(module)
    sys.modules["build"] = own_build
    return module.check_level


def fetch(address: str, parameters: dict[str, str]) -> dict:
    with urllib.request.urlopen(f"{address}?{urllib.parse.urlencode(parameters)}", timeout=100) as response:
        return json.load(response)


def decimal(text: str | None) -> float:
    return float(text.replace(".", "").replace(",", ".")) if text else math.nan


def ibge_marks(bounds: tuple[float, ...] = (-35.04, -8.18, -34.84, -7.91)) -> np.ndarray:
    marks = {}
    for layer in ("BDG_RN", "BDG_GPS"):
        answer = fetch(
            IBGE,
            {
                "service": "WFS",
                "version": "1.0.0",
                "request": "GetFeature",
                "typeName": f"CGED:{layer}",
                "outputFormat": "application/json",
                "bbox": ",".join(map(str, bounds)),
            },
        )
        for feature in answer["features"]:
            properties = feature["properties"]
            height = decimal(properties["ALT_NORMAL"] or properties["ALT_ORTO"])
            if "GPS" in properties["FONTECOORD"] and math.isfinite(height):
                position = feature["geometry"]["coordinates"][:2]
                marks[round(position[0], 6), round(position[1], 6)] = height
    return np.array([(*position, height) for position, height in marks.items()])


def city_marks() -> np.ndarray:
    answer = fetch(CITY_MARKS, {"where": "1=1", "outFields": "altitudege", "outSR": "4326", "f": "json"})
    return np.array(
        [
            (*feature["geometry"]["points"][0][:2], feature["attributes"]["altitudege"] + GEOID_UNDULATION)
            for feature in answer["features"]
        ]
    )


def contour_points(bounds: tuple[float, ...]) -> np.ndarray:
    parameters = {
        "where": "1=1",
        "outFields": "ELEVATION",
        "geometry": ",".join(map(str, bounds)),
        "geometryType": "esriGeometryEnvelope",
        "inSR": "4326",
        "outSR": "4326",
        "geometryPrecision": "6",
        "f": "json",
    }
    features = fetch(CONTOURS, parameters)["features"]
    west, south, east, north = bounds
    points = np.concatenate(
        [
            np.column_stack([np.array(path)[::10, :2], np.full(len(path[::10]), feature["attributes"]["ELEVATION"])])
            for feature in features
            for path in feature["geometry"]["paths"]
        ]
    )
    x, y = points[:, 0], points[:, 1]
    return points[(x > west) & (x < east) & (y > south) & (y < north)]


def report(name: str, errors: np.ndarray) -> None:
    if errors.size:
        absolute = np.abs(errors)
        print(
            f"  {name:44} n {errors.size:6}  viés {np.median(errors):+6.2f}  mediano {np.median(absolute):5.2f}  "
            f"p90 {np.percentile(absolute, 90):5.2f}"
        )


class Comparison:
    def __init__(self) -> None:
        self.rows, self.columns = window_nodes()
        self.before = read_nodes(SURFACE.output, "<i2", self.rows, self.columns).astype(np.float32)
        after = read_nodes(OUTPUT, "<i2", self.rows, self.columns).astype(np.float32)
        self.after = without_lowering(after, listed_cells(OUTPUT), self.rows, self.columns)
        self.water = read_nodes(WATER, "u1", self.rows, self.columns)
        self.city = city_weight(self.rows, self.columns)
        self.buildings = read_building_ground()
        self.scale = np.array([LONGITUDE_SCALE, 1]) * METERS_PER_DEGREE
        self.tree = cKDTree(self.buildings[:, :2] * self.scale)

    def at(self, grid: np.ndarray, points: np.ndarray) -> np.ndarray:
        rows = (90 - points[:, 1]) / NODE_DEGREES - self.rows[0]
        columns = (points[:, 0] + 180) / NODE_DEGREES - self.columns[0]
        return map_coordinates(grid, [rows, columns], order=1, mode="constant")

    def compare(self, title: str, points: np.ndarray) -> None:
        inside = self.at((self.city == 1).astype(np.float32), points) == 1
        dry = self.at((self.water != LAND).astype(np.float32), points) == 0
        points = points[inside & dry]
        distance = self.tree.query(points[:, :2] * self.scale)[0]
        hill = (points[:, 2] > HILL_HEIGHT) & (points[:, 1] > HILL_SOUTH)
        before, after = self.at(self.before, points) - points[:, 2], self.at(self.after, points) - points[:, 2]
        grounded = points[:, 2] < self.at(self.before, points) + STRUCTURE_HEIGHT
        print(title)
        for name, chosen in (
            ("tudo", np.ones(len(points), bool)),
            ("sem marcos sobre construções", grounded),
            ("plano construído", (distance < BUILT_RADIUS) & ~hill),
            ("morros da Zona Norte", hill),
            ("morros, sem marcos sobre construções", hill & grounded),
            ("área livre", (distance >= BUILT_RADIUS) & ~hill),
        ):
            report(f"{name}, antes", before[chosen])
            report(f"{name}, depois", after[chosen])


def check_unchanged(comparison: Comparison) -> bool:
    outside = comparison.city == 0
    wet = (comparison.water != LAND) | (comparison.before <= 0)
    same = comparison.before == comparison.after
    changed_outside, changed_wet = np.count_nonzero(~same & outside), np.count_nonzero(~same & wet)
    print(f"Alterados fora da área: {changed_outside}. Alterados em água ou altura até 0: {changed_wet}.")
    lowered = np.count_nonzero((comparison.after <= 0) & (comparison.before > 0))
    print(f"Terra que passou a 0 ou menos: {lowered} pontos")
    return changed_outside == changed_wet == 0


def check_levels() -> bool:
    check_level = load_regional_check()
    region = replace(SURFACE, output=OUTPUT)
    results = [check_level(region, level) for level in range(MIN_LEVEL, MAX_LEVEL + 1)]
    for level in range(MIN_LEVEL, MAX_LEVEL):
        rows, columns = window_nodes()
        scale = 2 ** (MAX_LEVEL - level)
        x, y = (int(nodes[nodes.size // 2] // scale // TILE_CELLS) for nodes in (columns, rows))
        coarse = read_tile(OUTPUT, "<i2", level, x, y)
        left, above = 2 * x, 2 * y
        fine = np.zeros((2 * TILE_CELLS + 1, 2 * TILE_CELLS + 1))
        for down in (0, 1):
            for right in (0, 1):
                area = np.s_[down * TILE_CELLS : (down + 1) * TILE_CELLS + 1]
                across = np.s_[right * TILE_CELLS : (right + 1) * TILE_CELLS + 1]
                fine[area, across] = read_tile(OUTPUT, "<i2", level + 1, left + right, above + down)
        difference = coarse[1:-1, 1:-1] - regional.coarsen_band(fine)
        print(f"Nível {level} contra a média do {level + 1}: diferença máxima {np.abs(difference).max():.2f} m")
        results.append(bool(np.abs(difference).max() <= 1.01))
    return all(results)


def report_relief(comparison: Comparison) -> None:
    city = (comparison.city == 1) & (comparison.water == LAND)
    flat = city & (comparison.after < 8)
    for name, grid in (("antes", comparison.before), ("depois", comparison.after)):
        steps = np.abs(np.diff(grid, axis=1))[flat[:, 1:] & flat[:, :-1]]
        print(
            f"Relevo {name}: degrau entre vizinhos no plano, igual {np.mean(steps == 0):.1%}, "
            f"2 m ou mais {np.mean(steps >= 2):.1%}; ponto mais alto da cidade {grid[city].max():.0f} m"
        )
    edge = (comparison.city > 0) & (comparison.city < 1)
    for name, grid in (("antes", comparison.before), ("depois", comparison.after)):
        steps = np.abs(np.diff(grid, axis=1))[edge[:, 1:] & edge[:, :-1]]
        print(f"Faixa de emenda {name}: degrau p95 {np.percentile(steps, 95):.0f} m, máximo {steps.max():.0f} m")


def check_false_hills() -> bool:
    cells = listed_cells(OUTPUT)
    if not len(cells):
        print(f"Morros falsos de prédios de {LARGE_AREA_M2} m² ou mais: etapa não aplicada")
        return False
    rows, columns = region_nodes()
    margin, shape = regional.MAX_LEVEL_MARGIN, (rows.size, columns.size)
    after = read_region(OUTPUT, "<i2", margin, shape).astype(np.float32)
    before = without_lowering(after, cells, rows, columns)
    water = read_region(WATER, "u1", margin, shape)
    changed = before != after
    raised, wet = np.count_nonzero(after > before), np.count_nonzero(changed & ((water != LAND) | (before <= 0)))
    sunk = np.count_nonzero(changed & (after <= 0))
    print(f"Morros falsos: {np.count_nonzero(changed)} pontos alterados, maior rebaixo {(before - after).max():.0f} m")
    print(f"Pontos erguidos: {raised}. Alterados em água: {wet}. Terra que passou a 0 ou menos: {sunk}")
    grid = Comparison.__new__(Comparison)
    grid.rows, grid.columns = rows, columns
    marks = ibge_marks(SURFACE.bounds)
    old, new = grid.at(before, marks) - marks[:, 2], grid.at(after, marks) - marks[:, 2]
    moved = np.abs(old - new) > 0.01
    print(f"Marcos do IBGE na região: {len(marks)}, sobre pontos rebaixados {np.count_nonzero(moved)}")
    for position, error, result in zip(marks[moved], old[moved], new[moved]):
        print(f"  {position[1]:.5f} {position[0]:.5f} erro antes {error:+.2f} m, depois {result:+.2f} m")
    report("marcos do IBGE na região, antes", old)
    report("marcos do IBGE na região, depois", new)
    grew = np.abs(new).sum() > np.abs(old).sum() + 0.01
    return not (raised or wet or sunk or grew)


def main() -> None:
    results = [check_levels(), check_false_hills()]
    comparison = Comparison()
    results.append(check_unchanged(comparison))
    report_relief(comparison)
    comparison.compare("Marcos do IBGE", ibge_marks())
    comparison.compare("Marcos da Prefeitura", city_marks())
    for name, bounds in CONTOUR_SAMPLES.items():
        comparison.compare(f"Curvas de nível de 1 m, {name}", contour_points(bounds))
    if not all(results):
        raise SystemExit("Verificação com falhas.")
    print("Verificação concluída sem falhas.")


if __name__ == "__main__":
    main()
