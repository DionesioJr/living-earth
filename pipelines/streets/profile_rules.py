from dataclasses import dataclass

SOURCE = (
    "DNER, Manual de Projeto Geométrico de Rodovias Rurais (IPR-706, 1999): "
    "rampas máximas no Quadro 5.5.2.1 (p. 124), K mínimo no Quadro 5.5.3.2 (p. 128), "
    "gabarito vertical na p. 129 e declividade transversal na p. 146"
)


@dataclass(frozen=True)
class ClassRule:
    order: int
    design_class: str
    speed_km_h: int
    maximum_grade: float
    crest_k: int
    sag_k: int
    smoothing_m: float
    fidelity: float
    largest_correction_m: float


RULES = {
    "motorway": ClassRule(17, "0, relevo ondulado", 80, 0.04, 29, 24, 70.0, 1.0, 8.0),
    "motorway_link": ClassRule(16, "III, montanhoso", 40, 0.08, 5, 7, 35.0, 0.8, 6.0),
    "trunk": ClassRule(15, "I, ondulado", 80, 0.045, 29, 24, 60.0, 1.0, 7.0),
    "trunk_link": ClassRule(14, "III, montanhoso", 40, 0.08, 5, 7, 35.0, 0.8, 6.0),
    "primary": ClassRule(13, "II, ondulado", 60, 0.05, 14, 15, 50.0, 1.0, 5.0),
    "primary_link": ClassRule(12, "III, montanhoso", 40, 0.08, 5, 7, 30.0, 0.8, 4.0),
    "secondary": ClassRule(11, "III, ondulado", 60, 0.06, 14, 15, 45.0, 0.9, 4.0),
    "secondary_link": ClassRule(10, "III, montanhoso", 40, 0.08, 5, 7, 30.0, 0.8, 4.0),
    "tertiary": ClassRule(9, "IV-A, ondulado", 40, 0.06, 5, 7, 35.0, 0.8, 4.0),
    "tertiary_link": ClassRule(8, "IV-A, montanhoso", 40, 0.08, 5, 7, 25.0, 0.7, 3.0),
    "busway": ClassRule(7, "III, ondulado", 60, 0.06, 14, 15, 40.0, 0.7, 3.0),
    "road": ClassRule(6, "IV-B, montanhoso", 30, 0.10, 2, 4, 25.0, 0.6, 3.0),
    "unclassified": ClassRule(6, "IV-B, montanhoso", 30, 0.10, 2, 4, 25.0, 0.6, 3.0),
    "residential": ClassRule(6, "IV-B, montanhoso", 30, 0.10, 2, 4, 25.0, 0.6, 3.0),
    "living_street": ClassRule(5, "IV-B, montanhoso", 30, 0.10, 2, 4, 20.0, 0.5, 2.0),
    "service": ClassRule(4, "IV-B, montanhoso", 30, 0.10, 2, 4, 20.0, 0.5, 2.0),
    "pedestrian": ClassRule(3, "a pé, sem limite do manual", 30, 0.15, 2, 4, 15.0, 0.5, 2.0),
    "cycleway": ClassRule(2, "bicicleta, sem limite do manual", 30, 0.10, 2, 4, 20.0, 0.5, 2.0),
    "track": ClassRule(1, "sem pavimento, sem limite do manual", 30, 0.18, 2, 4, 15.0, 0.4, 2.0),
    "path": ClassRule(0, "a pé, sem limite do manual", 30, 0.25, 2, 4, 10.0, 0.4, 1.5),
}

CLEARANCE_M = 5.5
CROSS_FALL = {"asphalt": 0.02, "concrete": 0.015, "unpaved": 0.03, "stones": 0.025}
UNPAVED = ("unpaved", "compacted", "dirt", "earth", "ground", "mud", "sand", "clay", "gravel", "fine_gravel", "pebblestone", "grass")
STONES = ("sett", "cobblestone", "unhewn_cobblestone", "paving_stones", "grass_paver")
DEFAULT_WIDTH_M = {
    "motorway": 11.0,
    "trunk": 11.0,
    "primary": 10.0,
    "secondary": 9.0,
    "tertiary": 8.0,
    "unclassified": 7.0,
    "residential": 7.0,
    "road": 7.0,
    "busway": 7.0,
    "motorway_link": 6.0,
    "trunk_link": 6.0,
    "primary_link": 5.5,
    "secondary_link": 5.5,
    "tertiary_link": 5.5,
    "living_street": 5.0,
    "pedestrian": 5.0,
    "service": 4.5,
    "track": 3.5,
    "cycleway": 2.5,
    "path": 1.5,
}


def rule_of(street: dict) -> ClassRule:
    return RULES.get(street["class"], RULES["road"])


def width_of(street: dict) -> float:
    default = DEFAULT_WIDTH_M.get(street["class"], 7.0)
    source = street.get("width")
    if source and 0 < source <= default * 3:
        return source
    marks = street.get("marks", {})
    lanes = marks.get("lanes") or 0
    plausible = lanes <= 7 and (street["oneway"] or lanes % 2 == 0)
    return max(default, lanes * 2.7) if plausible else default


def cross_fall_of(street: dict) -> float:
    surface = street.get("marks", {}).get("surface")
    if surface in UNPAVED or (surface is None and street["class"] in ("track", "path")):
        return CROSS_FALL["unpaved"]
    if surface in STONES:
        return CROSS_FALL["stones"]
    if surface and surface.startswith("concrete"):
        return CROSS_FALL["concrete"]
    return CROSS_FALL["asphalt"]
