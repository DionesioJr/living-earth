# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import json
import zlib
from collections import defaultdict

from distances import metres
from names import is_drawable, normalize
from regions import REGIONS, output_path

FIELDS = 6
KINDS = ("landmark", "hospital", "shopping", "school", "square", "church", "restaurant", "shop", "hotel")
MAXIMUM_BYTES = 3_000_000
REPEATED_M = 60
SAMPLES = {
    "recife": (
        ("marco zero", "landmark", (-34.8713, -8.0631)),
        ("paco do frevo", "landmark", (-34.8716, -8.0614)),
        ("instituto ricardo brennand", "landmark", (-34.9628, -8.0639)),
        ("mercado de sao jose", "landmark", (-34.8777, -8.0685)),
        ("torre malakoff", "landmark", (-34.8710, -8.0609)),
        ("forte das cinco pontas", "landmark", (-34.8809, -8.0718)),
        ("real hospital portugues", "hospital", (-34.8984, -8.0653)),
        ("shopping recife", "shopping", (-34.9049, -8.1193)),
        ("parque da jaqueira", "square", (-34.9048, -8.0372)),
    ),
}


def main() -> None:
    parser = argparse.ArgumentParser(description="Confere os lugares conhecidos de uma cidade.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    folder = output_path(region)
    metadata = json.loads((folder / "metadata.json").read_text(encoding="utf-8"))
    rows = [line.split("\t") for line in zlib.decompress((folder / "places.bin").read_bytes()).decode().splitlines()]
    problems = [f"linha inválida: {row}" for row in rows if len(row) != FIELDS or row[1] not in KINDS or not row[0]]
    if problems:
        raise SystemExit("\n".join(problems[:20]))
    west, south, east, north = REGIONS[region]
    seen = defaultdict(list)
    for name, kind, prominence, latitude, longitude, area in rows:
        point = float(longitude), float(latitude)
        if not (west <= point[0] <= east and south <= point[1] <= north):
            problems.append(f"fora da região: {name}")
        if not all(map(is_drawable, name + area)):
            problems.append(f"letra que a fonte não desenha: {name}")
        if not 0 <= int(prominence) <= 100:
            problems.append(f"destaque inválido: {name}")
        if any(metres(point, other) <= REPEATED_M for other in seen[normalize(name), kind]):
            problems.append(f"repetido: {name} ({kind})")
        seen[normalize(name), kind].append(point)
    for wanted, kind, point in SAMPLES.get(region, ()):
        found = [row for row in rows if wanted in normalize(row[0]) and row[1] == kind]
        if not any(metres(point, (float(row[4]), float(row[3]))) <= 500 for row in found):
            problems.append(f"{wanted} ({kind}) ausente ou longe: {[(row[0], row[3], row[4]) for row in found][:4]}")
    size = sum(path.stat().st_size for path in folder.iterdir())
    if size > MAXIMUM_BYTES:
        problems.append("os arquivos passam de 3 MB")
    if metadata["place_count"] != len(rows):
        problems.append("contagem diferente dos metadados")
    print(f"{region}: {len(rows)} lugares, {size / 1e6:.2f} MB, {metadata['kinds']}")
    for problem in problems[:20]:
        print(f"FALHA: {problem}")
    if problems:
        raise SystemExit(f"{len(problems)} falhas")
    print("Verificação concluída sem falhas")


if __name__ == "__main__":
    main()
