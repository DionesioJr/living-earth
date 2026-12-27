from facade_descriptions import floor, style

ATTRIBUTION = (
    "Prédios de Bonito (PE) descritos a partir da foto \"Igreja Matriz de Bonito em Pernambuco\", de Marinelson "
    "Almeida (CC BY 2.0, Wikimedia Commons), e de observação escrita do lugar. Contornos: Overture Maps Foundation e "
    "© colaboradores do OpenStreetMap (ODbL)"
)

PHOTOS = ["Igreja Matriz de Bonito em Pernambuco. (13631875264).jpg"]

MATRIZ = dict(wall="#e0b866", trim="#f2eee2", frame="#6b4429", plinth="#c9a457", rail="#efeade")
CHAPEL = dict(wall="#eadfc4", trim="#f7f3e8", frame="#5c3326", plinth="#8c2f2a", rail="#3c3c40")
CITY_HALL = dict(wall="#eeb224", trim="#f6f1e2", frame="#e8e6df", plinth="#e9e6da", rail="#ecebe6")
COUNCIL = dict(wall="#5f6670", trim="#e9e9e4", frame="#e6e6e0", plinth="#4b5058", rail="#ecebe6")
STATION = dict(wall="#e8d27a", trim="#6fae8c", frame="#4a5258", plinth="#c6ad5c", rail="#55595c")

CULTURE = dict(wall="#e6decb", trim="#6b3a2e", frame="#8a6a45", plinth="#8f8b80", rail="#4a3a32")

CLAY_ROOF = "#9a5238"
FIBRE_ROOF = "#77756f"
SLAB_ROOF = "#8d8a83"
DOME = {"shape": "bell", "color": "#4b4f55", "drum": "#f2eee2", "radius_m": 2.1, "finial_m": 2.8}
CHAPEL_DOME = {"shape": "pointed", "color": "#8c2f2a", "drum": "#f7f3e8", "radius_m": 1.3, "finial_m": 1.4}
MATRIZ_FRONT_TOWARD = 276.0


HOUSE_PAINTS = {"orange": "#d9772f", "blue": "#2f4fb0", "lime": "#b7c94a", "red": "#a8332f"}
STREET_HOUSES = {
    "Praça São Sebastião": {
        "12e66d44-b164-4363-9f51-4bc2001a2128": "orange",
        "de68f011-d54d-44ce-95b9-3aeeda6b6120": "blue",
        "38f5d5e2-cf84-4823-a9e1-1cfd618d3c20": "lime",
    },
    "Rua Cônego Cavalcante": {"c5d27b3f-3285-4e17-9c00-df3cfd6c55df": "red"},
}


def house(wall: str) -> dict:
    colors = {"wall": wall, "trim": "#f4f1e8", "frame": "#f0ede4", "plinth": "#8f887c", "rail": "#d9d8d2"}
    return style(colors, 2.1, [floor(3.6, "rect", "door", 1.1, 0.05, 2.8, crown="arc")], parapet_m=1.0,
                 plinth_m=0.5, pilasters=True)


def street_houses() -> dict:
    return {identifier: {"style": f"bn_house_{paint}", "height_m": 4.6, "roof": CLAY_ROOF}
            for houses in STREET_HOUSES.values() for identifier, paint in houses.items()}


def styles() -> dict:
    houses = {f"bn_house_{name}": house(wall) for name, wall in HOUSE_PAINTS.items()}
    return houses | {
        "bn_matriz_front": style(MATRIZ, 3.3, [
            floor(5.0, "arch", "door", 1.6, 0.1, 4.3),
            floor(4.4, "arch", "glass", 1.2, 0.8, 3.7, balcony="each"),
        ], parapet_m=1.3, plinth_m=0.9, pilasters=True, balustrade=True),
        "bn_matriz_side": style(MATRIZ, 3.4, [
            floor(5.0, "rect", "shutter", 1.3, 1.1, 3.5, crown="arc"),
            floor(4.4, "rect", "shutter", 1.2, 0.9, 3.0, crown="arc"),
        ], parapet_m=1.0, plinth_m=0.9, pilasters=True),
        "bn_matriz_tower": style(MATRIZ, 5.2, [
            floor(5.4, "arch", "door", 2.1, 0.1, 4.6),
            floor(4.8, "arch", "glass", 1.5, 0.8, 4.0, balcony="each"),
            floor(4.2, "arch", "glass", 1.1, 0.9, 2.9),
            floor(5.6, "arch", "void", 1.6, 1.1, 4.4),
        ], parapet_m=1.4, plinth_m=0.9, pilasters=True, balustrade=True),
        "bn_chapel": style(CHAPEL, 2.8, [
            floor(4.2, "arch", "door", 1.3, 0.1, 3.4),
            floor(3.8, "arch", "glass", 1.1, 0.9, 3.2),
        ], parapet_m=0.9, plinth_m=0.7, pilasters=True),
        "bn_city_hall": style(CITY_HALL, 2.9, [
            floor(3.8, "rect", "glass", 1.3, 1.0, 2.7),
            floor(3.6, "rect", "glass", 1.3, 1.0, 2.6),
        ], parapet_m=0.7, plinth_m=0.8),
        "bn_council": style(COUNCIL, 2.8, [floor(4.2, "rect", "glass", 1.4, 0.9, 3.0)], parapet_m=1.4, plinth_m=0.6),
        "bn_culture": style(CULTURE, 4.6, [
            floor(4.4, "rect", "shutter", 0.9, 1.6, 2.6),
            floor(3.8, "rect", "shutter", 0.9, 1.0, 2.4),
        ], cornices=False, parapet_m=0.9, plinth_m=0.9, pilasters=True),
        "bn_station": style(STATION, 3.0, [floor(4.2, "rect", "grille", 1.5, 1.7, 2.6)], parapet_m=0.9,
                            plinth_m=0.5, pilasters=True),
    }


def matriz() -> dict:
    return {
        "style": "bn_matriz_side",
        "fronts": [{"toward": MATRIZ_FRONT_TOWARD, "spread": 80, "style": "bn_matriz_front"}],
        "height_m": 11.0,
        "roof": CLAY_ROOF,
        "roof_kind": "hip",
        "towers": [{"toward": MATRIZ_FRONT_TOWARD, "offset_m": 2.5, "width_m": 5.4, "height_m": 22.0, "style": "bn_matriz_tower",
                    "dome": DOME}],
    }


def buildings() -> dict:
    return street_houses() | {
        "9afcc58e-f94c-4ef9-b08b-dbb4337bb51e": matriz(),
        "0d1abd77-4dd4-4947-b976-7a6ebb877efd": {
            "style": "bn_chapel", "height_m": 8.9, "roof": CLAY_ROOF, "roof_kind": "gable",
            "towers": [{"toward": 150.0, "offset_m": -10.0, "width_m": 3.6, "height_m": 11.5, "style": "bn_chapel",
                        "dome": CHAPEL_DOME}],
        },
        "6fb98166-efc2-443e-bdcf-34627b92e33a": {"style": "bn_city_hall", "height_m": 8.1, "roof": CLAY_ROOF,
                                                 "roof_kind": "hip"},
        "e04a2235-038b-4549-acf6-67a3fd106f65": {"style": "bn_council", "height_m": 5.6, "roof": SLAB_ROOF},
        "0b8019d0-943b-4b17-b9f9-2d82a8c13392": {"style": "bn_culture", "height_m": 9.0, "roof": FIBRE_ROOF,
                                                 "roof_kind": "gable"},
        "4c046ed1-aad4-40d6-994d-e15b7ebb62d6": {"style": "bn_station", "height_m": 5.1, "roof": FIBRE_ROOF,
                                                 "roof_kind": "gable"},
    }
