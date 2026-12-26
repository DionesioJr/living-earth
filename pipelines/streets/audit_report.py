import csv
import json
import math
from collections import Counter, defaultdict
from datetime import date
from pathlib import Path

from audit_rules import GAP_KINDS, RULES

PREFIX = "Checagem automática"
UNTOUCHED = ("", "A conferir")
EASE = {
    "building_on_road": (9, 8, 6, "recortar o prédio pela pista, ou estreitar a pista pelo vão medido"),
    "building_on_sidewalk": (5, 7, 6, "recortar o prédio pela calçada"),
    "width_over_facades": (8, 7, 8, "largura da pista pelo vão entre fachadas, quando a fonte não informa"),
    "dirt_drawn_paved": (9, 7, 9, "piso de terra pelo indicador de pavimentação da Prefeitura"),
    "surface_unknown": (6, 6, 8, "usar o indicador da Prefeitura e a imagem de satélite aberta"),
    "surface_estimated": (3, 4, 4, "confirmar com o indicador da Prefeitura"),
    "sidewalk_unknown": (6, 5, 6, "calçada gerada entre a pista e a fachada"),
    "width_assumed": (4, 6, 7, "largura medida pelo vão entre fachadas ou pelas faces de quadra"),
    "height_missing": (5, 6, 5, "altura pelo raster 2.5D já usado e pelos pavimentos da Prefeitura"),
    "pole_in_road": (7, 9, 9, "empurrar o poste para fora da pista com a largura atual"),
    "sign_in_road": (6, 9, 9, "reposicionar placa e semáforo na calçada"),
    "tree_in_road": (6, 6, 9, "afastar árvores da pista em todo o mapa, não só no detalhe da cidade"),
    "palm_in_road": (4, 7, 8, "afastar a palmeira ou revisar a largura da via"),
    "missing_crossing": (6, 8, 8, "estender o mobiliário de rua à área toda, com os nós do OSM"),
    "missing_signal": (5, 8, 8, "estender o mobiliário de rua à área toda"),
    "missing_sign": (3, 8, 8, "estender o mobiliário de rua à área toda"),
    "missing_bus_stop": (5, 8, 8, "estender o mobiliário de rua à área toda"),
    "missing_bin": (2, 7, 8, "estender o mobiliário de rua à área toda"),
    "missing_light": (3, 7, 7, "estender o mobiliário de rua à área toda"),
    "steep_terrain": (6, 4, 4, "alisar o terreno sob a rua"),
    "street_not_drawn": (9, 8, 6, "republicar os blocos de rua"),
    "name_differs": (3, 4, 7, "conferir caso a caso: o OSM costuma estar mais atual"),
    "water_without_bridge": (7, 5, 4, "marcar ponte ou bueiro e conferir a máscara de água"),
    "rail_without_crossing": (4, 6, 6, "desenhar a passagem de nível no cruzamento"),
}


LABELS = {
    "building_on_road": "prédio sobre a pista",
    "building_on_sidewalk": "prédio sobre a calçada",
    "pole_in_road": "poste na pista",
    "sign_in_road": "placa ou semáforo na pista",
    "tree_in_road": "árvore na pista",
    "palm_in_road": "palmeira na pista",
    "dirt_drawn_paved": "via não pavimentada desenhada como pavimentada",
    "surface_unknown": "piso desconhecido",
    "surface_estimated": "piso estimado",
    "sidewalk_unknown": "calçada sem informação",
    "width_over_facades": "pista não cabe entre as fachadas",
    "width_assumed": "largura presumida",
    "steep_terrain": "degrau no terreno",
    "height_missing": "prédios sem altura medida",
    "missing_crossing": "faixa de pedestre não desenhada",
    "missing_signal": "semáforo não desenhado",
    "missing_sign": "placa não desenhada",
    "missing_bus_stop": "parada de ônibus não desenhada",
    "missing_bin": "lixeira não desenhada",
    "missing_light": "poste de luz não desenhado",
    "street_not_drawn": "rua fora do mapa",
    "name_differs": "nome diferente do cadastro",
    "water_without_bridge": "travessia de água sem ponte",
    "rail_without_crossing": "trilho sem passagem marcada",
}
LIMITS = (
    "Rua de terra: só o cadastro do Recife e o OpenStreetMap marcam. Fora do Recife, rua de terra sem marca "
    "passa como asfalto.",
    "O indicador da Prefeitura pode estar velho ou errado: P (parcial) não diz qual trecho é de terra.",
    "Calçada, meio-fio, buraco, cor e material das fachadas não têm fonte aberta por rua.",
    "Largura real da pista não tem fonte: a comparação é com o vão entre contornos de prédio, que também erram "
    "alguns metros.",
    "Árvores: a posição de cada tronco é gerada; o número na pista é uma expectativa, não uma contagem.",
    "Terreno em metros inteiros e células de 19 m: degrau pode ser ruído do modelo, e rampa curta some.",
    "Placas, lixeiras, faixas e postes de luz que ninguém pôs no OpenStreetMap nem na Prefeitura não aparecem.",
    "Nada aqui substitui olhar a rua: a lista diz onde o dado se contradiz, não como o lugar é.",
)


def key_of(row: dict) -> tuple:
    return row["Rua"], row["Bairro"], row["Município"]


def status_of(row: dict) -> bool:
    return row["Situação"] in UNTOUCHED or row["Situação"].startswith(PREFIX)


def counted(amount: int, word: str) -> str:
    return f"{amount} {word}{'s' if amount != 1 else ''}"


def status_text(problems: list[dict]) -> str:
    gaps = sum(item["kind"] in GAP_KINDS for item in problems)
    proven = len(problems) - gaps
    found = counted(proven, "problema") if proven else "sem problema"
    return f"{PREFIX}: {found}, {counted(gaps, 'lacuna')} de dado" if gaps else f"{PREFIX}: {found}"


def ordered(problems: list[dict]) -> list[dict]:
    return sorted(problems, key=lambda item: item["kind"] in GAP_KINDS)


def fill_row(row: dict, result: dict, today: str) -> dict:
    if not status_of(row):
        return row
    problems = result["problems"]
    differences = "; ".join([f"nota {result['grade']}", *(item["text"] for item in ordered(problems)[:4])])
    return row | {"Situação": status_text(problems), "Conferida em": today, "Diferenças": differences}


def write_checklist(source: Path, target: Path, results: dict) -> int:
    with source.open(encoding="utf-8-sig", newline="") as content:
        reader = csv.DictReader(content, delimiter=";")
        header, rows = reader.fieldnames, list(reader)
    today = date.today().strftime("%d/%m/%Y")
    filled = [fill_row(row, results[key_of(row)], today) if key_of(row) in results else row for row in rows]
    temporary = target.with_name(target.name + ".tmp")
    with temporary.open("w", encoding="utf-8-sig", newline="") as content:
        writer = csv.DictWriter(content, header, delimiter=";")
        writer.writeheader()
        writer.writerows(filled)
    temporary.replace(target)
    return sum(key_of(row) not in results for row in rows)


def write_ring(folder: Path, ring: int, streets: list[dict]) -> None:
    folder.mkdir(parents=True, exist_ok=True)
    content = json.dumps({"ring_km": ring, "streets": streets}, ensure_ascii=False, separators=(",", ":"))
    (folder / f"ring_{ring:02}.json").write_text(content, encoding="utf-8")


def totals(results: list[dict]) -> tuple[dict, dict]:
    kinds = {name: {"streets": 0, "count": 0, "metres": 0.0} for name in RULES}
    rings = defaultdict(lambda: {"streets": 0, "with_problems": 0, "grades": 0, "kinds": Counter()})
    for result in results:
        ring = rings[result["ring"]]
        ring["streets"] += 1
        ring["grades"] += result["grade"]
        ring["with_problems"] += any(item["kind"] not in GAP_KINDS for item in result["problems"])
        for item in result["problems"]:
            entry = kinds[item["kind"]]
            entry["streets"] += 1
            entry["count"] += item["count"]
            entry["metres"] += item["metres"]
            ring["kinds"][item["kind"]] += 1
    return kinds, dict(sorted(rings.items()))


def priorities(kinds: dict) -> list[tuple]:
    rows = []
    for name, (impact, confidence, ease, action) in EASE.items():
        if kinds[name]["streets"]:
            rows.append((impact * confidence * ease, impact, confidence, ease, name, kinds[name]["streets"], action))
    return sorted(rows, reverse=True)


def street_line(result: dict, listed: int = 4) -> str:
    place = ", ".join(part for part in (result["neighbourhood"], result["municipality"]) if part)
    texts = "; ".join(item["text"] for item in ordered(result["problems"])[:listed]) or "sem problema"
    return f"{result['grade']:3} | {result['distance_km']:.2f} km | {result['name']} ({place}) | {texts}"


def kind_lines(kinds: dict) -> list[str]:
    lines = ["PROBLEMAS POR TIPO (tipo | ruas | ocorrências | metros | regra)"]
    for name, entry in sorted(kinds.items(), key=lambda item: -item[1]["streets"]):
        gap = " [lacuna de dado]" if name in GAP_KINDS else ""
        lines.append(f"{LABELS[name]}{gap} | {entry['streets']} | {entry['count']:.0f} | {entry['metres']:.0f} | "
                     f"{RULES[name].threshold}")
    return lines


def ring_lines(rings: dict) -> list[str]:
    lines = ["POR ANEL (km | ruas | com problema provado | nota média)"]
    lines += [f"{ring} | {entry['streets']} | {entry['with_problems']} | {entry['grades'] / entry['streets']:.1f}"
              for ring, entry in rings.items()]
    lines += ["", "RUAS POR TIPO E ANEL (tipo | " + " | ".join(str(ring) for ring in rings) + ")"]
    lines += [LABELS[name] + " | " + " | ".join(str(entry["kinds"][name]) for entry in rings.values())
              for name in RULES]
    return lines


def text_report(results: list[dict], absent: list[dict]) -> str:
    kinds, rings = totals(results)
    lines = [f"Ruas auditadas: {len(results)}", "", *kind_lines(kinds), "", *ring_lines(rings), "",
             "CORREÇÕES PARA TODAS AS RUAS (ICE | impacto | confiança | facilidade | tipo | ruas | ação)"]
    lines += [" | ".join(str(value) for value in (score, impact, confidence, ease, LABELS[name], streets, action))
              for score, impact, confidence, ease, name, streets, action in priorities(kinds)]
    lines += ["", "40 PIORES (nota | distância | rua | principais problemas)"]
    lines += [street_line(result) for result in
              sorted(results, key=lambda result: (result["grade"], result["distance_km"]))[:40]]
    first = sorted((result for result in results if result["ring"] == 1), key=lambda result: result["distance_km"])
    lines += ["", f"PRIMEIRO QUILÔMETRO, TABELA COMPLETA ({len(first)} ruas)"]
    lines += [street_line(result, len(result["problems"])) for result in first]
    lines += ["", f"VIAS DA PREFEITURA AUSENTES NO MAPA (não verificado): {len(absent)} nomes, "
              f"{math.fsum(item['metres'] for item in absent) / 1000:.1f} km"]
    lines += [f"{item['ring']} km | {item['name']} | {item['metres']:.0f} m | {item['lat']}, {item['lon']}"
              for item in sorted(absent, key=lambda item: -item["metres"])[:40]]
    lines += ["", "O QUE O DADO ABERTO NÃO PROVA", *LIMITS]
    return "\n".join(lines) + "\n"
