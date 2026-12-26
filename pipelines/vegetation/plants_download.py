import argparse
import json
import urllib.request
from pathlib import Path

CLIENT = "earth-vegetation-pipeline/1.0"
API = "https://api.polyhaven.com/files/"
MODELS = (
    "grass_medium_01",
    "grass_medium_02",
    "grass_bermuda_01",
    "shrub_01",
    "shrub_02",
    "shrub_04",
    "fern_02",
    "weed_plant_02",
    "anthurium_botany_01",
    "calathea_orbifolia_01",
    "periwinkle_plant",
    "flower_gazania",
    "wild_rooibos_bush",
    "dandelion_01",
)


def fetch(url: str) -> bytes:
    request = urllib.request.Request(url, headers={"User-Agent": CLIENT})
    with urllib.request.urlopen(request, timeout=120) as response:
        return response.read()


def save(path: Path, folder: Path, url: str) -> None:
    target = path.resolve()
    if folder.resolve() not in target.parents:
        raise ValueError(f"caminho fora da pasta: {path}")
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_bytes(fetch(url))


def download(name: str, output: Path) -> None:
    files = json.loads(fetch(API + name))
    model = files["gltf"]["1k"]["gltf"]
    folder = output / name
    folder.mkdir(parents=True, exist_ok=True)
    save(folder / f"{name}.gltf", folder, model["url"])
    for relative, item in model["include"].items():
        save(folder / relative, folder, item["url"])
    alpha = files.get("Alpha") or files.get("opacity")
    if alpha:
        formats = alpha["1k"]
        kind = "png" if "png" in formats else "jpg"
        save(folder / f"alpha.{kind}", folder, formats[kind]["url"])
    print(name, flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa as plantas do Poly Haven (CC0).")
    parser.add_argument("output", type=Path)
    output = parser.parse_args().output
    for name in MODELS:
        download(name, output)


if __name__ == "__main__":
    main()
