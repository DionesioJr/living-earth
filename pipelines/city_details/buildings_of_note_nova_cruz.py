from facade_descriptions import floor, style

ATTRIBUTION = (
    "Nova Cruz II (Igarassu): fachadas e cores ilustrativas, descritas por escrito a partir de observação do lugar, "
    "sem imagem nem medida de terceiros. Contornos: © colaboradores do OpenStreetMap (ODbL), Overture Maps "
    "Foundation e Google Open Buildings (CC BY 4.0). Alturas estimadas com Google Open Buildings 2.5D Temporal "
    "(CC BY 4.0)"
)

PHOTOS = []

ROOF_TILE = "#a4553a"


def styles() -> dict:
    door = floor(3.4, "rect", "shutter", 2.4, 0.05, 2.7)
    window = floor(3.0, "rect", "glass", 1.1, 1.0, 2.3)
    return {
        "nc2_school": style(dict(wall="#eceae2", trim="#3f8f56", frame="#2b5ea8", plinth="#2f62ab", rail="#2b5ea8"),
                            2.8, [floor(3.6, "rect", "glass", 1.6, 1.2, 2.6)], cornices=False, parapet_m=0.2,
                            plinth_m=1.0),
        "nc2_church": style(dict(wall="#557d62", trim="#e8e8e0", frame="#e8e8e0", plinth="#8d8f86", rail="#e8e8e0"),
                            2.4, [floor(3.2, "rect", "door", 1.4, 0.05, 2.5), floor(3.0, "rect", "glass", 1.0, 0.8, 2.3)],
                            pilasters=True, parapet_m=0.3, plinth_m=0.8),
        "nc2_stone_tile": style(dict(wall="#aaa49a", trim="#e4ddc8", frame="#d9d9d4", plinth="#8f8a82",
                                     rail="#e6e6e2"), 2.6,
                                [floor(2.9, "rect", "door", 1.2, 0.05, 2.4),
                                 floor(2.9, "rect", "glass", 1.6, 0.9, 2.4)], cornices=False, parapet_m=0.3,
                                plinth_m=0.6),
        "nc2_navy_shop": style(dict(wall="#232d45", trim="#1b2234", frame="#d8d8d4", plinth="#2a2c33",
                                    rail="#d8d8d4"), 3.0, [door, window], cornices=False, parapet_m=0.4,
                               plinth_m=0.3),
        "nc2_yellow_shop": style(dict(wall="#e3b63c", trim="#f1e2ac", frame="#7a5a2c", plinth="#e8e6de",
                                      rail="#d8d8d4"), 3.2, [door, window], cornices=False, parapet_m=0.8,
                                 plinth_m=0.5),
        "nc2_green_shop": style(dict(wall="#5e9a58", trim="#e6e4da", frame="#e6e4da", plinth="#77776f",
                                     rail="#d8d8d4"), 3.0, [door], cornices=False, parapet_m=0.5, plinth_m=0.2),
        "nc2_turquoise_house": style(dict(wall="#4fb3a9", trim="#e9e7df", frame="#f0efe8", plinth="#6f8f8a",
                                          rail="#d8d8d4"), 2.4, [window], cornices=False, parapet_m=0.2,
                                     plinth_m=0.6),
    }


def buildings() -> dict:
    return {
        "a44bd2e8-d8a4-4b23-bc8b-a59d7c58152c": {"style": "nc2_school", "height_m": 3.8, "roof": ROOF_TILE,
                                                 "roof_kind": "hip"},
        "995c0a44-39cf-45c0-95e5-6e6ce337938c": {"style": "nc2_church", "height_m": 6.2, "roof": "#9a9a94",
                                                 "roof_kind": "gable"},
        "cb1441ff-480e-48c1-9bad-61bb9cc83cfe": {"style": "nc2_stone_tile", "height_m": 5.8, "roof": ROOF_TILE,
                                                 "roof_kind": "hip"},
        "a2ff3986-01b1-43b6-b2d7-8fda0e39a456": {"style": "nc2_navy_shop", "height_m": 6.0, "roof": ROOF_TILE},
        "8d97907a-bc53-4ec9-8218-ab722b149523": {"style": "nc2_yellow_shop", "height_m": 4.6, "roof": ROOF_TILE},
        "19383598-778b-4836-b202-11ee64bd848d": {"style": "nc2_green_shop", "height_m": 3.8, "roof": "#9a9a94"},
        "3b60e765-8df0-48cf-93fe-f65cd0c3551c": {"style": "nc2_turquoise_house", "height_m": 3.2, "roof": ROOF_TILE,
                                                 "roof_kind": "gable"},
    }
