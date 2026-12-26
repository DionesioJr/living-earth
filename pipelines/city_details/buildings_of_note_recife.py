from facade_descriptions import dome, floor, part, sobrado, style

ATTRIBUTION = (
    "Fachadas do Recife Antigo descritas a partir de fotos abertas: Portal da Copa/ME (CC BY 3.0 br), "
    "Wilfredo Rodríguez (CC0), Marcos Elias de Oliveira Júnior (CC0), Lais Castro, Karlavidal, "
    "Antoine Guillas, Pedro P. Palazzo, Joelkaula, Leonaardog, Ricardo André Frantz (CC BY-SA), "
    "A. Júnior e Abdias Jr (CC BY 2.0). Lista em assets/licenses/buildings_of_note.txt"
)

PHOTOS = [
    "Recife Antigo, Recife (PE).jpg",
    "CAIXA Cultural - Recife - Pernambuco - Brasil.jpg",
    "Former Bolsa de Valores building, now Caixa Cultural, at Marco Zero, Recife.jpg",
    "Antiga Bolsa de Valores, hoje Caixa Cultural..jpg",
    "Caixa Cultural, Recife (PE).jpg",
    "Associação Comercial de Pernambuco building at Marco Zero, Recife.jpg",
    "Fachadas da Associação Comercial de Pernambuco e da Caixa Cultural no Recife.JPG",
    "Praça Rio Branco (Recife).jpg",
    "\"2022-07-31\" Praça Rio Branco (Recife).jpg",
    "Praça Rio Branco, Recife (PE).jpg",
    "Synagogue Kahal Zua Israel, Rua Bom Jesus, Recife Antigo, Recife.jpg",
    "Sobrados na Rua do Bom Jesus, Recife.JPG",
    "Casarios antigos na Rua do Bom Jesus no Recife.jpg",
    "Rua do Bom Jesus (2013) 1.jpg",
    "Bom Jesus street, Old Recife - Recife, Pernambuco, Brazil(2).jpg",
    "Rua do Bom Jesus - Recife Antigo - Recife, Pernambuco, Brasil (8646644308).jpg",
    "Torre malakoff.jpg",
    "(1) Marco Zero (Recife).jpg",
]

CAIXA = dict(wall="#e3c679", trim="#f1e9d0", frame="#e6e2d6", plinth="#77757a", rail="#e8e0cc")
ACP = dict(wall="#e3b866", trim="#f4eedc", frame="#6e2a22", plinth="#8b8178", rail="#f0e8d6")
SANTANDER = dict(wall="#d9d2bd", trim="#f5f2e8", frame="#e4e2da", plinth="#4c3c37", rail="#2c2c30")
BLUE = dict(wall="#a7c3dc", trim="#f3f5f4", frame="#eef0ec", plinth="#c9c9c2", rail="#e8eaea")
GREEN = dict(wall="#c9d9a2", trim="#efefe0", frame="#eeeee4", plinth="#9b9a90", rail="#2e2e32")
MALAKOFF = dict(wall="#ebe2c2", trim="#f6f2e3", frame="#45444a", plinth="#b9b09a", rail="#3a3a3e")
SYNAGOGUE = dict(wall="#e8dec2", trim="#f7f4ea", frame="#7c2029", plinth="#bdb6a4", rail="#561a20")
NOVOTEL_FRONT = dict(wall="#b4b8b6", trim="#f6f7f4", frame="#5a9a90", plinth="#9a9c9b", rail="#c3d0cf")
NOVOTEL_STREET = dict(wall="#67696b", trim="#f2f3f0", frame="#5a9a90", plinth="#9a9c9b", rail="#c3d0cf")
NOVOTEL_END = dict(wall="#eceeeb", trim="#f6f7f4", frame="#22315c", plinth="#b9bab6", rail="#c3d0cf")
NOVOTEL = "df0280d3-f7d4-42a7-9b64-d00317175c61"


def novotel_front(colors: dict) -> dict:
    rooms = [floor(3.2, "rect", "shutter", 5.6, 0.1, 2.9, balcony="continuous") for _ in range(5)]
    return style(colors, 6.2, [floor(8.0, "arch", "void", 4.8, 0.05, 7.2), *rooms],
                 parapet_m=0.5, plinth_m=0.4)


def novotel_end() -> dict:
    slits = [floor(3.2, "rect", "glass", 1.3, 1.0, 2.3) for _ in range(4)]
    return style(NOVOTEL_END, 22.0, [
        floor(8.0, "arch", "glass", 8.0, 0.1, 6.8),
        *slits,
        floor(3.2, "rect", "shutter", 11.0, 1.5, 2.9),
    ], parapet_m=0.5, plinth_m=0.4, cornices=False)


def styles() -> dict:
    return {
        "caixa_side": style(CAIXA, 3.1, [
            floor(8.0, "arch", "grille", 2.1, 0.7, 7.0),
            floor(5.0, "rect", "glass", 1.3, 0.8, 3.9, crown="arc"),
            floor(4.6, "rect", "glass", 1.25, 0.8, 3.5),
        ], parapet_m=1.5, plinth_m=1.4, pilasters=True),
        "caixa_corner": style(CAIXA, 2.9, [
            floor(4.8, "rect", "grille", 1.25, 1.1, 4.2, centre_width_m=2.6),
            floor(3.2, "rect", "grille", 1.2, 0.5, 2.0),
            floor(5.0, "rect", "shutter", 1.25, 0.8, 3.9, crown="triangle"),
            floor(4.6, "rect", "shutter", 1.2, 0.8, 3.5),
        ], parapet_m=1.5, plinth_m=1.4, pilasters=True),
        "acp_side": style(ACP, 2.5, [
            floor(6.0, "rect", "door", 1.35, 0.1, 5.0),
            floor(5.2, "rect", "glass", 1.25, 0.1, 4.1, balcony="each", crown="arc"),
            floor(4.8, "arch", "glass", 1.2, 0.7, 3.9),
        ], parapet_m=1.2, plinth_m=1.1, pilasters=True, rustication=True, balustrade=True),
        "acp_front": style(ACP, 2.5, [
            floor(6.0, "rect", "door", 1.35, 0.1, 5.0, centre_width_m=4.2),
            floor(5.2, "arch", "glass", 1.25, 0.1, 4.7, balcony="each", centre_width_m=5.0),
            floor(4.8, "arch", "glass", 1.2, 0.7, 3.9),
        ], parapet_m=1.2, plinth_m=1.1, pilasters=True, rustication=True, balustrade=True),
        "santander": style(SANTANDER, 3.0, [
            floor(7.0, "arch", "grille", 2.2, 1.7, 5.8),
            floor(4.8, "rect", "glass", 1.25, 0.1, 3.7, balcony="each", crown="triangle"),
            floor(4.4, "arch", "glass", 1.15, 0.6, 3.5),
        ], parapet_m=1.4, plinth_m=1.6, pilasters=True, balustrade=True),
        "blue_palace": style(BLUE, 2.5, [
            floor(5.6, "rect", "shutter", 1.8, 0.1, 4.6),
            floor(4.8, "rect", "glass", 1.3, 0.1, 3.8, balcony="continuous", crown="arc"),
            floor(4.6, "rect", "glass", 1.25, 0.5, 3.6),
            floor(4.4, "arch", "glass", 1.15, 0.6, 3.5),
        ], parapet_m=1.4, plinth_m=0.8, pilasters=True, balustrade=True),
        "green_corner": style(GREEN, 2.6, [
            floor(5.0, "rect", "door", 1.6, 0.1, 3.8),
            floor(4.8, "arch", "glass", 1.3, 0.1, 3.9, balcony="continuous"),
            floor(4.4, "rect", "shutter", 1.2, 0.6, 3.4),
            floor(4.0, "arch", "glass", 1.1, 0.6, 3.1),
        ], parapet_m=1.0, plinth_m=0.6, pilasters=True),
        "malakoff_tower": style(MALAKOFF, 5.6, [
            floor(9.5, "arch", "void", 1.6, 1.2, 4.0, centre_width_m=4.4),
            floor(5.2, "arch", "glass", 1.6, 0.9, 4.0),
            floor(5.2, "arch", "glass", 1.6, 0.9, 4.0),
            floor(5.4),
        ], parapet_m=1.2, plinth_m=0.8, rail="#3a3a3e"),
        "malakoff_wing": style(MALAKOFF, 3.6, [
            floor(5.6, "arch", "grille", 1.7, 1.0, 4.4),
            floor(4.4, "arch", "glass", 1.6, 0.6, 3.6),
        ], parapet_m=1.0, plinth_m=0.8),
        "synagogue": style(SYNAGOGUE, 2.4, [
            floor(5.0, "arch", "door", 1.5, 0.05, 4.1),
            floor(5.0, "arch", "door", 1.4, 0.05, 4.2, balcony="each"),
        ], parapet_m=1.3, plinth_m=0.5),
        "craft_centre": style(dict(wall="#e4ddc8", trim="#f2eee0", frame="#53565a", plinth="#8d877a", rail="#3a3a3e"), 4.0, [
            floor(5.4, "rect", "door", 2.2, 0.1, 3.9),
            floor(4.6, "rect", "glass", 1.7, 0.8, 3.0),
        ], parapet_m=0.6, plinth_m=0.6, pilasters=True),
        "craft_front": style(dict(wall="#d9d6cc", trim="#8a3a34", frame="#33383e", plinth="#8d877a", rail="#3a3a3e"), 3.0, [
            floor(5.4, "ribbon", "glass", 1.0, 0.1, 5.0),
            floor(4.6, "ribbon", "glass", 1.0, 0.3, 4.0),
        ], parapet_m=0.6, cornices=False),
        "open_warehouse": style(dict(wall="#e9e5d8", trim="#f4f1e6", frame="#6b6f72", plinth="#8d877a", rail="#8d8d8a"), 3.8, [
            floor(5.2, "rect", "void", 3.1, 0.1, 4.5),
            floor(4.8, "rect", "shutter", 2.6, 0.9, 3.5),
        ], parapet_m=0.3, plinth_m=0.5, pilasters=True),
        "round_glass_tower": style(dict(wall="#aeb0ac", trim="#cfccc2", frame="#1b2026", plinth="#77746c", rail="#555555"), 1.6, [
            floor(6.0, "rect", "glass", 1.2, 0.3, 5.0),
            *[floor(3.4, "ribbon", "glass", 1.0, 1.0, 3.3) for _ in range(8)],
        ], parapet_m=0.8, cornices=False),
        "ribbon_block": style(dict(wall="#b9955f", trim="#cdb98c", frame="#3b3226", plinth="#6e6050", rail="#3a3a3e"), 1.7, [
            floor(4.2, "rect", "door", 1.4, 0.1, 3.3),
            *[floor(3.6, "ribbon", "glass", 1.0, 1.3, 3.0) for _ in range(3)],
        ], parapet_m=0.8, cornices=False),
        "iron_white": sobrado("#eceae2", "#f8f7f2", "#5a3b2c", 4, rail="#26262a", balcony="each"),
        "orange_frames": sobrado("#ece4d4", "#d9622c", "#d9622c", 4, rail="#d9622c", balcony="continuous", width=1.8),
        "tiled_arches": style(dict(wall="#c6d2c4", trim="#e8e6da", frame="#5a2c26", plinth="#8b857a", rail="#2b2b2e"), 2.3, [
            floor(5.2, "arch", "door", 1.5, 0.05, 4.2),
            floor(5.2, "arch", "glass", 1.4, 0.05, 4.2, balcony="continuous"),
        ], parapet_m=1.6, plinth_m=0.5, pilasters=True),
        "bj_light_blue": sobrado("#b6d3e6", "#f6f7f5", "#c8632c", 3, balcony="each", top="arch"),
        "bj_crimson": sobrado("#a83845", "#f0e6de", "#e8e2d8", 4, balcony="each"),
        "bj_salmon": sobrado("#e7b49c", "#f7ece2", "#7a3428", 4, balcony="each", top="arch"),
        "bj_ochre": sobrado("#d8a548", "#f3e8cc", "#6e3a24", 4, balcony="continuous"),
        "bj_blue": sobrado("#8ec3dd", "#f5f7f6", "#2f5a48", 4, balcony="each"),
        "bj_orange": sobrado("#de7f4f", "#f6e7d8", "#6b2c22", 4, balcony="continuous", top="arch"),
        "bj_cream": sobrado("#ece2c6", "#f8f4e8", "#5c4434", 3, balcony="each", top="arch"),
        "bj_pink": sobrado("#ebc3c8", "#faf2f0", "#2f4a3c", 4, balcony="each"),
        "bj_olive": sobrado("#a99c5c", "#e9e2c4", "#4e3a28", 4, balcony="each", top="arch"),
        "bj_corner_blue": sobrado("#9dbfdd", "#f4f6f6", "#eef0ee", 4, balcony="continuous", balustrade=True, top="arch"),
        "novotel_water": novotel_front(NOVOTEL_FRONT),
        "novotel_street": novotel_front(NOVOTEL_STREET),
        "novotel_end": novotel_end(),
        "attic_caixa": part(CAIXA),
        "attic_acp": part(ACP),
        "attic_santander": part(SANTANDER),
        "attic_blue": part(BLUE),
        "attic_green": part(GREEN),
    }


def buildings() -> dict:
    silver = dome("round", "#c4c0b4", "#aaa596", 2.5, finial_m=4.0)
    slate = dome("pointed", "#7b7f88", "#d9ce9f", 2.6, finial_m=2.4)
    gold = dome("round", "#c4983c", "#ece8da", 2.7, finial_m=1.6, is_open=True)
    white = dome("round", "#dfe4e8", "#f1f3f2", 1.8, finial_m=1.4, is_open=True)
    grey = dome("round", "#8d9096", "#ebe2c2", 2.8, finial_m=1.0)
    entries = {
        "recife:686697": {"style": "caixa_side", "roof": "#a2503a",
                          "fronts": [{"toward": 170, "spread": 60, "style": "caixa_corner"}]},
        "recife:528227": {"style": "attic_caixa", "from_m": 19.0, "height_m": 24.0, "dome": silver},
        "recife:528228": {"style": "attic_caixa", "from_m": 19.0, "height_m": 24.0, "dome": silver},
        "recife:686696": {"style": "acp_side", "roof": "#6e6a66",
                          "fronts": [{"toward": 127, "spread": 64, "style": "acp_front"}],
                          "pediments": [{"toward": 127, "width_m": 8.0, "rise_m": 2.0, "is_curved": True,
                                         "finial_m": 2.4}]},
        "recife:528286": {"style": "attic_acp", "from_m": 17.2, "dome": slate},
        "recife:528287": {"style": "attic_acp", "from_m": 17.2, "dome": slate},
        "recife:528654": {"style": "attic_acp", "from_m": 17.2, "dome": slate, "height_m": 26.4},
        "recife:528923": {"style": "attic_acp"},
        "recife:529235": {"style": "attic_acp"},
        "recife:686460": {"style": "santander", "roof": "#8a867e"},
        "recife:528111": {"style": "attic_santander", "from_m": 17.8, "height_m": 25.4, "dome": gold},
        "recife:528077": {"style": "attic_santander"},
        "recife:529010": {"style": "attic_santander"},
        "recife:686459": {"style": "blue_palace", "roof": "#c9ccc8"},
        "recife:528112": {"style": "attic_blue", "from_m": 25.2, "dome": white},
        "recife:528439": {"style": "attic_blue"},
        "recife:686461": {"style": "green_corner", "roof": "#8f8c84"},
        "recife:530407": {"style": "attic_green"},
        "recife:528542": {"style": "attic_green"},
        "recife:530205": {"style": "malakoff_tower", "has_merlons": True, "roof": "#9a968a",
                          "clocks": [{"toward": 283, "height_m": 22.6, "radius_m": 1.2}]},
        "recife:529154": {"style": "malakoff_tower", "from_m": 25.3, "height_m": 30.6, "dome": grey},
        "recife:685759": {"style": "malakoff_wing", "roof": "#8f8c84"},
        "recife:685759-2": {"style": "malakoff_wing", "roof": "#8f8c84"},
        "recife:686719": {"style": "craft_centre", "roof": "#a9abaa", "roof_kind": "gable",
                          "fronts": [{"toward": 200, "spread": 60, "style": "craft_front"}]},
        "recife:686412": {"style": "open_warehouse", "roof": "#c8612d", "roof_kind": "hip"},
        "recife:686454": {"style": "round_glass_tower", "roof": "#8c8a84"},
        "recife:686454-2": {"style": "round_glass_tower", "roof": "#8c8a84"},
        "recife:686462": {"style": "ribbon_block"},
        "recife:686470": {"style": "synagogue", "height_m": 11.8, "roof_kind": "hip", "roof": "#94503a"},
        "recife:686471": {"style": "synagogue", "height_m": 11.8, "roof_kind": "hip", "roof": "#8a4a36"},
        NOVOTEL: {"style": "novotel_water", "height_m": 24.5, "roof": "#cdd0cc",
                  "fronts": [{"toward": 295, "spread": 60, "style": "novotel_street"},
                             {"toward": 25, "spread": 60, "style": "novotel_end"},
                             {"toward": 205, "spread": 60, "style": "novotel_end"}]},
    }
    rows = {
        "680359": "tiled_arches", "686463": "iron_white", "686464": "orange_frames", "686465": "bj_cream",
        "686466": "bj_light_blue", "686467": "bj_blue", "686468": "bj_light_blue", "686469": "bj_pink",
        "686472": "bj_salmon", "686473": "bj_cream", "686474": "bj_ochre", "686475": "bj_light_blue",
        "686699": "bj_light_blue", "686700": "bj_crimson", "686701": "bj_salmon", "686702": "bj_ochre",
        "686703": "bj_blue", "686704": "bj_orange", "686705": "bj_cream", "686706": "bj_light_blue",
        "686707": "bj_pink", "686708": "bj_ochre", "686695": "bj_salmon",
        "686339": "bj_corner_blue", "686338": "bj_salmon", "686337": "bj_olive", "686336": "bj_cream",
        "686335": "bj_light_blue", "686334": "bj_ochre",
    }
    for number in ("530665", "531003", "531079", "686525"):
        entries[f"recife:{number}"] = {"is_modern": True}
    for number, name in rows.items():
        entries[f"recife:{number}"] = {"style": name, "roof_kind": "hip"}
    entries["recife:680359"]["height_m"] = 12.5
    return entries
