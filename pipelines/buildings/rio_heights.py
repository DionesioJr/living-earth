# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "shapely>=2.1"]
# ///
import json
import math
import zlib
from collections import Counter

import numpy as np
import shapely
from shapely import STRtree

from regions import DATA

CITY = "rio_de_janeiro"
SURVEY = DATA / f"source/buildings/{CITY}/survey.npy"
FOLDER = DATA / f"regions/{CITY}/buildings"
DONE = DATA / f"work/{CITY}/measured"
TILE_DEGREES = 180 / 2**14
LOWEST_M, HIGHEST_M = 2.0, 175.0
SLENDEREST = 7.0
NEAR_DEGREES = 5.0 / 111_000
SHARE_PERCENTILE = 75


def survey_by_tile() -> dict:
    rows = np.load(SURVEY)
    height = rows["height"]
    rows = rows[np.isfinite(height) & (height >= LOWEST_M) & (height <= HIGHEST_M)]
    x, y = rows["x"] / 1e7, rows["y"] / 1e7
    keys = np.floor((x + 180) / TILE_DEGREES).astype(np.int64) * 100_000
    keys += np.floor((90 - y) / TILE_DEGREES).astype(np.int64)
    order = np.argsort(keys, kind="stable")
    keys, table = keys[order], np.column_stack((x, y, rows["height"]))[order]
    found, starts = np.unique(keys, return_index=True)
    ends = np.append(starts[1:], keys.size)
    return {(int(k // 100_000), int(k % 100_000)): table[a:b] for k, a, b in zip(found, starts, ends)}


def measured_heights(buildings: list, points: np.ndarray) -> dict:
    polygons = shapely.polygons([shapely.linearrings(b["rings"][0]) for b in buildings])
    geometries = shapely.points(points[:, :2])
    tree = STRtree(geometries)
    found = {}
    owners, inside = tree.query(polygons, predicate="intersects")
    for index in np.unique(owners):
        found[int(index)] = float(np.percentile(points[inside[owners == index], 2], SHARE_PERCENTILE))
    empty = [i for i in range(len(buildings)) if i not in found]
    if empty:
        owners, near = tree.query_nearest(polygons[empty], max_distance=NEAR_DEGREES, all_matches=False)
        for position, point in zip(owners, near):
            found[empty[int(position)]] = float(points[point, 2])
    return found


def plausible(ring: list, height: float) -> bool:
    points = np.asarray(ring) * (111_000 * math.cos(math.radians(ring[0][1])), 111_000)
    points = points - points[0]
    area = abs(float(np.dot(points[:-1, 0], points[1:, 1]) - np.dot(points[1:, 0], points[:-1, 1]))) / 2
    return height <= 20 or height <= SLENDEREST * math.sqrt(area)


def main() -> None:
    survey = survey_by_tile()
    counts = Counter()
    DONE.mkdir(parents=True, exist_ok=True)
    for path in sorted(FOLDER.glob("*/*.bin")):
        x, y = int(path.parent.name), int(path.stem)
        marker = DONE / f"{x}_{y}.json"
        if marker.exists():
            counts.update(json.loads(marker.read_text()))
            continue
        own = Counter()
        buildings = json.loads(zlib.decompress(path.read_bytes()))["buildings"]
        near = [survey[key] for dx in (-1, 0, 1) for dy in (-1, 0, 1) if (key := (x + dx, y + dy)) in survey]
        found = measured_heights(buildings, np.concatenate(near)) if near else {}
        for index, building in enumerate(buildings):
            if index in found and plausible(building["rings"][0], found[index]):
                building["height"] = round(found[index], 1)
                building["height_source"] = "measured"
            own[building["height_source"] or "unknown"] += 1
        content = json.dumps({"buildings": buildings}, ensure_ascii=False, separators=(",", ":")).encode()
        temporary = path.with_name(path.name + ".tmp")
        temporary.write_bytes(zlib.compress(content, 9))
        temporary.replace(path)
        marker.write_text(json.dumps(own))
        counts.update(own)
    metadata_path = FOLDER / "metadata.json"
    metadata = json.loads(metadata_path.read_text(encoding="utf-8"))
    if "measured_heights" not in metadata:
        metadata["source"] += "; Instituto Pereira Passos, Edificações 2019 (LiDAR), alturas"
        metadata["attribution"] += "; Instituto Pereira Passos, Prefeitura da Cidade do Rio de Janeiro (CC BY 4.0)"
        metadata["license"] = "ODbL-1.0; alturas do IPP: CC-BY-4.0"
    metadata["measured_heights"] = {
        "source": "IPP, CadLog/Edificacoes_2019, campo altura, levantamento LiDAR de 2019",
        "license": "CC BY 4.0",
        "method": "Percentil 75 das alturas dos prédios do levantamento cujo centro cai no contorno; "
                  "sem nenhum, o centro mais próximo a até 5 m. "
                  "Descartadas alturas acima de 175 m e torres finas demais para o contorno (erro de LiDAR ou antena).",
        "counts": dict(counts),
    }
    metadata_path.write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(dict(counts))


if __name__ == "__main__":
    main()
