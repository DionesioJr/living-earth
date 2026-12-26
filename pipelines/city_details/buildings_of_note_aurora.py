from facade_descriptions import floor, style

ATTRIBUTION = (
    "Casario da Rua da Aurora descrito a partir de fotos de Leonaardog (CC BY-SA 4.0) e Wilfredo Rodríguez "
    "(CC BY-SA 4.0), no Wikimedia Commons"
)

PHOTOS = [
    "Rua da Aurora seen across the Capibaribe River, Recife.jpg",
    "\"2022-07-20\" - Rua da Aurora, Recife - PE.jpg",
]

FRONT_TOWARD = 124.0
RAIL = "#2c2c30"
PLINTH = "#8b857a"


def house(wall: str, trim: str, frame: str, heights: list, bay_m: float, opening: str = "rect",
          fill: str = "shutter", balcony: str = "each", parapet_m: float = 0.9, pilasters: bool = True,
          **extra) -> dict:
    colors = {"wall": wall, "trim": trim, "frame": frame, "plinth": PLINTH, "rail": RAIL}
    width = round(bay_m * 0.55, 2)
    floors = [floor(heights[0], "arch", "door", round(width * 1.15, 2), 0.05, round(heights[0] * 0.82, 2))]
    for level, height in enumerate(heights[1:], start=1):
        dressing = {"balcony": balcony} if level == 1 and balcony != "none" else {}
        sill = 0.05 if dressing else 0.7
        floors.append(floor(height, opening, fill, width, sill, round(height * 0.8, 2), **dressing))
    return style(colors, bay_m, floors, parapet_m=parapet_m, plinth_m=0.5, pilasters=pilasters, **extra)


def styles() -> dict:
    return {
        "aurora_green": house("#b3cdaa", "#eef1e6", "#f1f2ea", [6.4, 6.0, 5.6], 2.3, opening="arch",
                              fill="glass"),
        "aurora_yellow": house("#dcbc52", "#f6efd4", "#f3eedc", [5.9, 5.5, 5.1], 2.2, opening="arch",
                               fill="glass"),
        "aurora_pink": house("#dbb4b6", "#f5ece9", "#f3efe9", [6.0, 5.6], 2.2, opening="arch", fill="glass",
                             parapet_m=1.3),
        "aurora_light_blue": house("#9fbcd8", "#f2f4f4", "#eef1ef", [5.0, 4.7], 2.2, fill="glass",
                                   parapet_m=1.2),
        "aurora_red": house("#9e353a", "#f1ebe2", "#f4efe6", [5.5, 5.5], 2.2, opening="arch", fill="glass",
                            balcony="continuous", parapet_m=1.5),
        "aurora_worn_grey": house("#98928a", "#b9b3a6", "#463a33", [6.6, 5.8, 5.4], 2.2, parapet_m=1.0),
    }


def gable(width_m: float, rise_m: float, is_curved: bool = False, finial_m: float = 0.0) -> list:
    return [{"toward": FRONT_TOWARD, "width_m": width_m, "rise_m": rise_m, "is_curved": is_curved,
             "finial_m": finial_m}]


def buildings() -> dict:
    tile, red_tile, slab = "#b0603e", "#a44c36", "#8f8d86"
    found = {
        "664916": {"style": "blue_palace", "roof": slab},
        "664914": {"style": "aurora_green", "roof": tile, "roof_kind": "gable"},
        "664913": {"style": "aurora_yellow", "roof": tile, "roof_kind": "gable"},
        "667579": {"style": "aurora_pink", "roof": tile, "roof_kind": "hip", "pediments": gable(5.0, 1.4, True)},
        "667577": {"style": "tiled_arches", "roof": slab},
        "664928": {"style": "aurora_light_blue", "roof": slab, "pediments": gable(3.6, 1.5, True, 0.4)},
        "664926": {"style": "aurora_red", "roof": tile, "roof_kind": "hip"},
        "667502": {"style": "synagogue", "roof": slab, "pediments": gable(11.0, 2.8)},
        "667503": {"style": "bj_light_blue", "roof": red_tile, "roof_kind": "hip"},
        "667560": {"style": "iron_white", "roof": slab, "pediments": gable(5.2, 2.4, True, 0.8)},
        "667561": {"style": "aurora_worn_grey", "roof": tile, "roof_kind": "hip"},
        "667562": {"style": "bj_pink", "roof": tile, "roof_kind": "hip"},
    }
    return {f"recife:{number}": entry for number, entry in found.items()}
