# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import json
import zlib
from collections import Counter

from sources import REGIONS, output_path, read_source

EXPECTED_STATIONS = {
    "recife": ("Recife", "Joana Bezerra", "Afogados", "Barro", "Jaboatão", "Camaragibe", "Cajueiro Seco",
               "Aeroporto", "Tancredo Neves"),
}
MARGIN_DEGREES = 0.05
HIGHEST_LIFT_M = 12.0


def spots_of(value):
    if isinstance(value, list):
        if len(value) == 5 and all(isinstance(item, (int, float)) for item in value):
            yield value
        else:
            for item in value:
                yield from spots_of(item)
    elif isinstance(value, dict):
        for item in value.values():
            yield from spots_of(item)


def main() -> None:
    parser = argparse.ArgumentParser(description="Confere os trilhos e estações publicados.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    output = output_path(region)
    metadata = json.loads((output / "metadata.json").read_text(encoding="utf-8"))
    counts, spots, bad_spans, powered_without_mast = Counter(), [], 0, False
    for path in output.glob("*/*.bin"):
        content = json.loads(zlib.decompress(path.read_bytes()))
        spans = content.pop("spans")
        for key, items in content.items():
            counts[key] += len(items)
        found = list(spots_of(content))
        bad_spans += sum(spot[3] >= len(spans) for spot in found)
        spots += found
    west, south, east, north = REGIONS[region]
    names = {station["name"] for station in metadata["stations"]}
    elements, _ = read_source(region)
    wired = any(e.get("tags", {}).get("electrified") == "contact_line" for e in elements)
    powered_without_mast = wired and not counts["masts"]
    checks = {
        "contagens do metadata iguais às dos blocos": dict(counts) == {k: v for k, v in metadata["counts"].items() if v},
        "tudo dentro da região": all(
            west - MARGIN_DEGREES <= s[0] <= east + MARGIN_DEGREES
            and south - MARGIN_DEGREES <= s[1] <= north + MARGIN_DEGREES
            for s in spots
        ),
        "alturas sobre o chão entre 0 e 12 m": all(0 <= s[2] <= HIGHEST_LIFT_M for s in spots),
        "vãos de viaduto válidos": not bad_spans,
        "mastros onde há rede aérea": not powered_without_mast,
        "estações principais presentes": set(EXPECTED_STATIONS.get(region, ())) <= names,
    }
    print(region, dict(counts))
    for text, passed in checks.items():
        print(f"  {'certo' if passed else 'ERRADO'}: {text}")
    if not all(checks.values()):
        raise SystemExit("Verificação com falhas.")
    print("Verificação concluída sem falhas.")


if __name__ == "__main__":
    main()
