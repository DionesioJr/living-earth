# /// script
# requires-python = ">=3.11"
# dependencies = ["pyshp==3.2.0", "shapely==2.2.0"]
# ///
import json
import math
import zlib
from collections import Counter

from build import LEVELS, collect_places, level_of, tile_of
from geography import distance_km
from sources import OUTPUT

FIELDS = ["id", "name", "kind", "rank", "population", "country", "point"]
CLUSTER_BYTES = 4096
MAXIMUM_DISK_BYTES = 60_000_000
SETTLEMENTS = {"capital", "city", "town"}
LANDMARKS = (
    ("Recife", SETTLEMENTS, "BR", (-34.88, -8.05), 15),
    ("Olinda", SETTLEMENTS, "BR", (-34.85, -8.01), 15),
    ("Caruaru", SETTLEMENTS, "BR", (-35.98, -8.28), 15),
    ("São Paulo", SETTLEMENTS, "BR", (-46.64, -23.55), 15),
    ("Londres", SETTLEMENTS, "GB", (-0.13, 51.51), 15),
    ("Tóquio", SETTLEMENTS, "JP", (139.69, 35.69), 15),
    ("Moscou", SETTLEMENTS, "RU", (37.62, 55.75), 15),
    ("Oceano Atlântico", {"ocean"}, None, (-25.0, -15.0), 3000),
    ("Oceano Atlântico", {"ocean"}, None, (-40.0, 40.0), 3000),
    ("Oceano Pacífico", {"ocean"}, None, (-120.0, -30.0), 3000),
    ("Oceano Pacífico", {"ocean"}, None, (-150.0, 35.0), 3000),
)


def read_tiles() -> tuple[list[dict], list[int], list[str]]:
    places, sizes, problems = [], [], []
    for level in LEVELS:
        count, size, files = 0, 0, 0
        for path in (OUTPUT / str(level)).glob("*/*.bin"):
            content = path.read_bytes()
            tile = int(path.parent.name), int(path.stem)
            for place in json.loads(zlib.decompress(content))["places"]:
                if list(place) != FIELDS or not place["name"]:
                    problems.append(f"campos inválidos em {path}: {place}")
                elif level_of(place["rank"]) != level or tile_of(place["point"], level) != tile:
                    problems.append(f"{place['name']} está no nível ou bloco errado: {path}")
                places.append(place)
                count += 1
            sizes.append(len(content))
            size += len(content)
            files += 1
        print(f"Nível {level}: {count} lugares, {files} arquivos, {size / 1e6:.2f} MB de dados")
    return places, sizes, problems


def check_places(places: list[dict], metadata: dict) -> list[str]:
    problems = []
    if repeated := [identifier for identifier, total in Counter(place["id"] for place in places).items() if total > 1]:
        problems.append(f"{len(repeated)} identificadores repetidos: {repeated[:5]}")
    keys = Counter((place["name"], place["kind"], place["country"], *place["point"]) for place in places)
    if repeated := [key for key, total in keys.items() if total > 1]:
        problems.append(f"{len(repeated)} lugares repetidos: {repeated[:5]}")
    expected = {place["id"]: place for place in collect_places()}
    found = {place["id"]: place for place in places}
    if expected != found:
        missing, extra = len(expected.keys() - found.keys()), len(found.keys() - expected.keys())
        problems.append(f"blocos diferentes das fontes: {missing} perdidos, {extra} sobrando")
    if not len(expected) == len(places) == metadata["place_count"]:
        problems.append(f"contagens: fontes {len(expected)}, blocos {len(places)}, metadados {metadata['place_count']}")
    return problems


def check_landmarks(places: list[dict]) -> list[str]:
    problems = []
    for name, kinds, country, point, limit in LANDMARKS:
        matches = [
            (distance_km(point, place["point"]), place)
            for place in places
            if place["name"] == name and place["kind"] in kinds and place["country"] == country
        ]
        distance, place = min(matches, key=lambda match: match[0], default=(math.inf, None))
        if distance > limit:
            problems.append(f"{name} ausente ou fora do lugar")
            continue
        print(
            f"{name}: {place['kind']}, nível {level_of(place['rank'])}, {place['point']}, "
            f"população {place['population']}, a {distance:.1f} km da referência"
        )
    return problems


def check_disk(sizes: list[int]) -> list[str]:
    sizes = [*sizes, (OUTPUT / "metadata.json").stat().st_size]
    allocated = sum(math.ceil(size / CLUSTER_BYTES) * CLUSTER_BYTES for size in sizes)
    print(f"Total: {len(sizes)} arquivos, {sum(sizes) / 1e6:.2f} MB de dados, {allocated / 1e6:.2f} MB em disco")
    return [] if allocated < MAXIMUM_DISK_BYTES else ["o total passa de 60 MB em disco"]


def main() -> None:
    metadata = json.loads((OUTPUT / "metadata.json").read_text(encoding="utf-8"))
    places, sizes, problems = read_tiles()
    if metadata["levels"] != list(LEVELS):
        problems.append("níveis dos metadados diferentes dos níveis do gerador")
    for kind, total in Counter(place["kind"] for place in places).most_common():
        print(f"  {kind}: {total}")
    problems += check_places(places, metadata) + check_landmarks(places) + check_disk(sizes)
    for problem in problems[:20]:
        print(f"FALHA: {problem}")
    if problems:
        raise SystemExit(f"{len(problems)} falhas")
    print("Verificação concluída sem falhas")


if __name__ == "__main__":
    main()
