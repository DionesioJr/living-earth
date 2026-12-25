# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import json
import zlib
from collections import Counter

from search_sources import INDEX, METADATA, MUNICIPALITIES

FIELDS = 9
MAXIMUM_BYTES = 15_000_000
SAMPLES = (
    ("Recife", "PE", "city"),
    ("Paulista", "PE", "city"),
    ("Paulista", "PB", "city"),
    ("Natal", "RN", "city"),
    ("São Paulo", "SP", "city"),
    ("Boa Viagem", "Recife, PE", "neighbourhood"),
    ("Boa Viagem", "CE", "city"),
    ("Pernambuco", "Brasil", "state"),
    ("Brasil", "", "country"),
    ("Paris", "Île-de-France, França", "city"),
)


def brazilian_municipalities() -> list[tuple[str, str]]:
    content = json.loads(MUNICIPALITIES.read_text(encoding="utf-8"))
    return [(item["nome"], item["regiao-imediata"]["regiao-intermediaria"]["UF"]["sigla"]) for item in content]


def main() -> None:
    metadata = json.loads(METADATA.read_text(encoding="utf-8"))
    rows = [line.split("\t") for line in zlib.decompress(INDEX.read_bytes()).decode().splitlines()]
    problems = [f"linha inválida: {row}" for row in rows if len(row) != FIELDS or not row[0] or not row[7]]
    shown = Counter((row[0], row[1], row[2]) for row in rows)
    if repeated := [key for key, total in shown.items() if total > 1]:
        problems.append(f"{len(repeated)} repetidos: {repeated[:5]}")
    municipalities = brazilian_municipalities()
    if missing := [key for key in municipalities if (*key, "city") not in shown]:
        problems.append(f"{len(missing)} municípios ausentes: {missing[:10]}")
    for name, where, kind in SAMPLES:
        if (name, where, kind) not in shown:
            found = [(row[1], row[2]) for row in rows if row[0] == name][:8]
            problems.append(f"{name}, {where} ({kind}) ausente. Encontrados: {found}")
    size = INDEX.stat().st_size + METADATA.stat().st_size
    if size > MAXIMUM_BYTES:
        problems.append("o índice passa de 15 MB")
    if metadata["place_count"] != len(rows):
        problems.append("contagem diferente dos metadados")
    brazil = Counter(row[2] for row in rows if row[8].split()[-1:] == ["brasil"])
    print(f"{len(rows)} lugares, {size / 1e6:.2f} MB, {len(municipalities)} municípios no IBGE")
    print(f"No Brasil: {sum(brazil.values())} {dict(brazil.most_common())}")
    for problem in problems[:20]:
        print(f"FALHA: {problem}")
    if problems:
        raise SystemExit(f"{len(problems)} falhas")
    print("Verificação concluída sem falhas")


if __name__ == "__main__":
    main()
