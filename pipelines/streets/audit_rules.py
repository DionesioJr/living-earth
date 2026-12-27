from dataclasses import dataclass

SAMPLE_M = 4.0
FACADE_STEP_M = 10.0
FACADE_REACH_M = 30.0
FACADE_FEWEST_SAMPLES = 3
BUILDING_DEPTH_M = 0.5
BUILDING_AREA_M2 = 2.0
SIDEWALK_M = 1.2
PASSAGE_HEIGHT_M = 2.5
OBJECT_DEPTH_M = 0.25
TREE_DEPTH_M = 0.3
TREE_REPORT_FROM = 0.5
MOST_TREES_PER_CELL = 2.0
GAP_MARGIN_M = 0.6
TERRAIN_WINDOW_M = 40.0
TERRAIN_STEEPEST = 0.25
RIVER_WET_M = 8.0
RASTER_WET_M = 30.0
RASTER_NEIGHBOUR_M = 20.0
LEVEL_CROSSING_M = 25.0
RAIL_LIFTED_M = 2.0
HEIGHT_FEWEST_BUILDINGS = 5
HEIGHT_SHARE = 0.5
FRONTAGE_M = 15.0
NEAR_STREET_M = 25.0
CITY_MATCH_M = 10.0
CITY_MATCH_DEGREES = 30.0
CITY_PRESENT_M = 15.0
CITY_MISSING_M = 30.0
CITY_MISSING_SHARE = 0.5
NAME_MISMATCH_SHARE = 0.7
SIDEWALK_SEARCH_M = 6.0
SIDEWALK_SHARE = 0.3
LISTED_ITEMS = 20
GAP_KINDS = {"width_assumed", "surface_unknown", "surface_estimated", "sidewalk_unknown", "height_missing"}
UNPAVED_SURFACES = {"unpaved", "compacted", "dirt", "earth", "ground", "mud", "sand", "clay", "dirt/sand",
                    "gravel", "fine_gravel", "pebblestone", "grass"}
NO_SIDEWALK_CLASSES = {"motorway", "motorway_link", "pedestrian", "living_street"}
POLE_KINDS = {"lamp", "petal", "arm", "lantern", "globe", "floodlight", "twin_arm"}
SIGN_KINDS = {"signal", "stop_sign", "give_way_sign", "speed_sign", "road_sign", "speed_camera"}
ACTIVE_RAIL = {"rail", "light_rail", "subway", "tram"}
DRAWN_WITHIN_M = {"crossing": 8.0, "waste_bin": 10.0, "sign": 15.0, "bus_stop": 20.0, "signal": 20.0,
                  "light": 15.0}


@dataclass(frozen=True)
class Rule:
    weight: float
    full_at: float
    fewest: float
    text: str
    threshold: str


RULES = {
    "building_on_road": Rule(35, 40, 1, "{count} prédio(s) sobre a pista ({value:.0f} m de rua)",
                             "entra mais de 0,5 m e mais de 2 m² na pista"),
    "building_on_sidewalk": Rule(8, 60, 3, "{count} prédio(s) sobre a calçada ({value:.0f} m)",
                                 "entra mais de 0,5 m na faixa de 1,2 m ao lado da pista"),
    "pole_in_road": Rule(10, 4, 1, "{count} poste(s) dentro da pista", "mais de 0,25 m para dentro da pista"),
    "sign_in_road": Rule(8, 2, 1, "{count} placa(s) ou semáforo(s) dentro da pista",
                         "mais de 0,25 m para dentro da pista"),
    "tree_in_road": Rule(10, 6, TREE_REPORT_FROM, "cerca de {value:.0f} árvore(s) dentro da pista",
                         "tronco a mais de 0,3 m para dentro; soma esperada de 0,5 ou mais"),
    "palm_in_road": Rule(6, 3, 1, "{count} palmeira(s) do Censo dentro da pista", "mais de 0,3 m para dentro"),
    "dirt_drawn_paved": Rule(30, 1, 0.3, "cadastro da Prefeitura diz não ou parcialmente pavimentada, "
                             "mapa desenha pavimento ({value:.0%})", "30% ou mais do comprimento com indicador N ou P (P vale metade)"),
    "surface_unknown": Rule(8, 1, 0.3, "piso sem fonte, desenhado como asfalto ({value:.0%})",
                            "30% ou mais sem OSM, sem Prefeitura e sem estimativa"),
    "surface_estimated": Rule(4, 1, 0.3, "piso estimado pelas ruas vizinhas ({value:.0%})",
                              "30% ou mais estimado"),
    "sidewalk_unknown": Rule(4, 1, 0.7, "calçada sem informação ({value:.0%})", "70% ou mais sem informação"),
    "width_over_facades": Rule(15, 1, 0.5, "pista mais larga que o vão entre as fachadas ({value:.0%} da rua)",
                               "mediana do vão entre fachadas menor que a largura + 0,6 m"),
    "width_assumed": Rule(3, 1, 0.9, "largura presumida pela classe da via", "90% ou mais sem largura na fonte nem medida pelas fachadas"),
    "steep_terrain": Rule(10, 3, 1, "{count} trecho(s) com degrau no terreno (até {value:.0f}% em 40 m)",
                          "rampa acima de 25% em 40 m, fora de ponte e túnel"),
    "height_missing": Rule(8, 1, HEIGHT_SHARE, "{count} prédios sem altura medida ({value:.0%})",
                           "metade ou mais dos 5 ou mais prédios da frente"),
    "missing_crossing": Rule(8, 3, 1, "{count} faixa(s) de pedestre do OSM não desenhada(s)", "nada a 8 m"),
    "missing_signal": Rule(6, 2, 1, "{count} semáforo(s) do OSM não desenhado(s)", "nada a 20 m"),
    "missing_sign": Rule(4, 2, 1, "{count} placa(s) do OSM não desenhada(s)", "nada a 15 m"),
    "missing_bus_stop": Rule(5, 3, 1, "{count} parada(s) de ônibus do OSM não desenhada(s)", "nada a 20 m"),
    "missing_bin": Rule(2, 2, 1, "{count} lixeira(s) do OSM não desenhada(s)", "nada a 10 m"),
    "missing_light": Rule(3, 5, 1, "{count} poste(s) de luz do OSM não desenhado(s)", "nada a 15 m"),
    "street_not_drawn": Rule(40, 1, 0.1, "{value:.0%} da rua não está no mapa", "10% ou mais das vias ausentes"),
    "name_differs": Rule(3, 1, 1, "nome diferente do cadastro da Prefeitura: {extra}",
                         "70% ou mais dos pontos casados com outro nome"),
    "water_without_bridge": Rule(25, 2, 1, "{count} travessia(s) de água sem ponte ({value:.0f} m)",
                                 "8 m ou mais em rio do OSM, ou 30 m na máscara de água"),
    "rail_without_crossing": Rule(15, 2, 1, "{count} cruzamento(s) com trilho sem passagem marcada",
                                  "trilho ativo ao nível, sem passagem de nível do OSM a 25 m"),
}


def penalty(name: str, value: float) -> float:
    rule = RULES[name]
    if value < rule.fewest:
        return 0.0
    return rule.weight * min(1.0, max(value, 0.0) / rule.full_at)


def problem(name: str, severity: float, value: float | None = None, count: float = 1, extra=None,
            metres: float = 0.0, items: list | None = None) -> dict | None:
    points = penalty(name, severity)
    if points <= 0:
        return None
    shown = severity if value is None else value
    return {"kind": name, "penalty": round(points, 2), "count": count, "metres": round(metres, 1),
            "text": RULES[name].text.format(count=count, value=shown, extra=extra),
            "items": (items or [])[:LISTED_ITEMS]}


def grade(problems: list[dict]) -> int:
    return max(0, round(100 - sum(item["penalty"] for item in problems)))
