# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import shutil
import urllib.parse
import urllib.request
from pathlib import Path

OVERPASS = "https://overpass-api.de/api/interpreter"
CLIENT = "earth-remarkable-buildings-pipeline/1.0"
MINIMUM_FREE_BYTES = 1024**3
QUERIES = {
    "recife": {
        "novotel_piers.json": '[out:json][timeout:60];way(around:260,-8.0698,-34.8765)["man_made"="pier"];out geom;',
    }
}


def download(query: str, target: Path) -> None:
    body = urllib.parse.urlencode({"data": query}).encode()
    request = urllib.request.Request(OVERPASS, data=body, headers={"User-Agent": CLIENT})
    partial = target.with_suffix(".partial")
    with urllib.request.urlopen(request, timeout=180) as response, partial.open("wb") as output:
        shutil.copyfileobj(response, output)
    partial.replace(target)


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa os dados abertos dos prédios notáveis.")
    parser.add_argument("--region", choices=QUERIES, required=True)
    parser.add_argument("--data", type=Path, default=Path("data"))
    arguments = parser.parse_args()
    folder = arguments.data / "source" / "remarkable_buildings" / arguments.region
    folder.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(folder).free < MINIMUM_FREE_BYTES:
        raise SystemExit("Menos de 1 GB livre no disco: download cancelado.")
    for name, query in QUERIES[arguments.region].items():
        download(query, folder / name)
        print(f"{name}: {(folder / name).stat().st_size} bytes")


if __name__ == "__main__":
    main()
