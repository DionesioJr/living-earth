# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2"]
# ///
import json
import sys
import time
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor

import numpy as np

from regions import DATA

SERVICE = "https://pgeo3.rio.rj.gov.br/arcgis/rest/services/CadLog/Edificacoes_2019/FeatureServer/0/query"
CLIENT = "earth-buildings-pipeline/1.0"
PAGE = 2000
TOTAL_LIMIT = 2_600_000
FOLDER = DATA / "source/buildings/rio_de_janeiro"
PARTS = FOLDER / "survey_parts"
ROW = np.dtype([("x", "<i4"), ("y", "<i4"), ("height", "<f4"), ("base", "<f4")])


def query(parameters: dict) -> dict:
    url = SERVICE + "?" + urllib.parse.urlencode(parameters | {"f": "json"})
    for attempt in range(5):
        try:
            request = urllib.request.Request(url, headers={"User-Agent": CLIENT})
            with urllib.request.urlopen(request, timeout=120) as response:
                content = json.load(response)
            if "error" not in content:
                return content
        except (OSError, ValueError) as problem:
            print(problem, flush=True)
        time.sleep(3 * (attempt + 1))
    raise SystemExit("O servidor da Prefeitura do Rio não respondeu.")


def number(value) -> float:
    return float("nan") if value is None else float(value)


def page(start: int, deadline: float) -> bool:
    path = PARTS / f"{start:07}.npy"
    if path.exists():
        return True
    if time.monotonic() > deadline:
        return False
    content = query({
        "where": f"objectid>{start} AND objectid<={start + PAGE}",
        "outFields": "altura,base",
        "returnGeometry": "false",
        "returnCentroid": "true",
        "outSR": 4326,
    })
    rows = [
        (round(f["centroid"]["x"] * 1e7), round(f["centroid"]["y"] * 1e7), number(f["attributes"]["altura"]),
         number(f["attributes"]["base"]))
        for f in content["features"] if f.get("centroid") and isinstance(f["centroid"].get("x"), float)
    ]
    np.save(path, np.array(rows, ROW))
    return True


def main() -> None:
    PARTS.mkdir(parents=True, exist_ok=True)
    last = query({
        "where": "1=1",
        "outStatistics": json.dumps([{"statisticType": "max", "onStatisticField": "objectid",
                                      "outStatisticFieldName": "last"}]),
    })["features"][0]["attributes"]
    highest = int(next(iter(last.values())))
    if highest > TOTAL_LIMIT:
        raise SystemExit(f"Numeração inesperada: {highest}")
    deadline = time.monotonic() + float(sys.argv[1] if len(sys.argv) > 1 else 540)
    starts = range(0, highest, PAGE)
    with ThreadPoolExecutor(4) as pool:
        left = sum(not done for done in pool.map(lambda start: page(start, deadline), starts))
    if left:
        print(f"Faltam {left} páginas. Rode de novo.")
        return
    rows = np.concatenate([np.load(PARTS / f"{start:07}.npy") for start in starts])
    np.save(FOLDER / "survey.npy", rows)
    for path in PARTS.iterdir():
        path.unlink()
    PARTS.rmdir()
    print(f"{rows.size} edificações do levantamento de {highest} registros")


if __name__ == "__main__":
    main()
