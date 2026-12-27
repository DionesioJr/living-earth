from facade_descriptions import dome, floor, style

ATTRIBUTION = (
    "Prédios de João Pessoa descritos a partir de fotos do Wikimedia Commons: \"Convento e Igreja de Santo Antônio\" "
    "(Fabio88jp, CC BY-SA 4.0, 2015), \"Catedral Basílica Nossa Senhora das Neves\" (Marquinhos, CC0, 2026), "
    "\"Hotel Globo - João Pessoa - 20240923123551\" (Yomanoel, CC BY-SA 4.0, 2024), \"Ponto de Cem Réis\" e "
    "\"Praça Antenor Navarro\" (Marcos Elias de Oliveira Júnior, CC0, 2022 e 2026) e \"Joao Pessoa Paraiba Farol "
    "do Cabo Branco2\" (Pbendito, CC BY-SA 2.5, 2006). Alturas, larguras de torres e a cor casa a casa da Praça "
    "Antenor Navarro são ilustrativas. Contornos: Overture Maps Foundation e © colaboradores do OpenStreetMap (ODbL)"
)

PHOTOS = [
    "Convento e Igreja de Santo Antônio e Casa de Oração e claustro da Ordem Terceira de São Francisco.jpg",
    "Catedral Basílica Nossa Senhora das Neves, João Pessoa (PB).jpg",
    "Hotel Globo - João Pessoa - 20240923123551.jpg",
    "Ponto de Cem Réis, João Pessoa (PB).jpg",
    "Praça Antenor Navarro, João Pessoa (PB).jpg",
    "Joao Pessoa Paraiba Farol do Cabo Branco2.jpg",
]

FRANCISCAN = dict(wall="#e7dcb8", trim="#6f685b", frame="#3f342a", plinth="#8d8576", rail="#4a4238")
CATHEDRAL = dict(wall="#d6a862", trim="#f4f2ea", frame="#f1efe8", plinth="#e4e1d8", rail="#ecebe6")
GLOBE = dict(wall="#e59a32", trim="#f1e3bd", frame="#8b8a74", plinth="#b9b4a4", rail="#f1e3bd")
PALACE = dict(wall="#dfae4e", trim="#f3eee0", frame="#6e5a40", plinth="#8a4a34", rail="#e8e2d0")
WHITE = dict(wall="#f2f2ee", trim="#f2f2ee", frame="#f2f2ee", plinth="#e6e6e0", rail="#f2f2ee")
STONE = dict(wall="#5d564b", trim="#6f685b", frame="#5d564b", plinth="#4f493f", rail="#5d564b")
BLACK = dict(wall="#1c1c1e", trim="#1c1c1e", frame="#1c1c1e", plinth="#1c1c1e", rail="#1c1c1e")

CLAY_ROOF = "#9a5238"
SLAB_ROOF = "#8d8a83"
TILE_DOME = dome("bell", "#cfc7a4", "#e7dcb8", 2.6, finial_m=2.2)
SPIRE = dome("pointed", "#d3a95c", "#f4f2ea", 2.0, finial_m=1.6)
NO_DOME = dome("round", "#f2f2ee", "#f2f2ee", 0.2)

ANTENOR_PAINTS = {
    "red": "#a62b33", "cream": "#e6d6ae", "blue": "#7fa9c9", "yellow": "#e3b84f", "green": "#a9c4a0",
    "pink": "#d99a92", "white": "#e9e7df",
}
ANTENOR_HOUSES = (
    "e31f5c72-f66a-437e-86f1-134f9a63f9f9", "7799c3cf-5eb2-446a-96db-829d5eecd6f5",
    "7de4b7e9-05d3-4930-bbb6-f2cbf294792f", "879a7c5b-350c-4cf8-8671-3960ea2f3ae4",
    "95afcff9-dcd8-4751-b453-bcefc7b05938", "e5345af9-d5e3-4d6b-a199-5513289504ac",
    "fd518ba7-d3fb-4098-96be-59472d1933d1", "86223298-11bf-4984-a9ab-80e46e1778a2",
    "349b5ae6-8b71-4d89-a7d7-dd5d29ecb5ac", "c50a6d5e-52de-489c-9b52-bc9b81cf9e02",
)
FRANCISCAN_FRONT = 230.0
CATHEDRAL_FRONT = 278.0
FAROL_BLACK_ID = "joao_pessoa:farol_black"
FAROL_WHITE_ID = "joao_pessoa:farol_white"


def antenor_style(wall: str) -> dict:
    colors = {"wall": wall, "trim": "#f4f1e8", "frame": "#efece2", "plinth": "#8f887c", "rail": "#2f2f33"}
    return style(colors, 2.2, [
        floor(4.2, "arch", "door", 1.25, 0.05, 3.4),
        floor(3.9, "rect", "glass", 1.1, 0.4, 3.0, crown="arc", balcony="each"),
    ], parapet_m=1.2, plinth_m=0.5, pilasters=True)


def styles() -> dict:
    found = {f"jp_house_{name}": antenor_style(wall) for name, wall in ANTENOR_PAINTS.items()}
    return found | {
        "jp_franciscan_front": style(FRANCISCAN, 3.0, [
            floor(5.6, "arch", "door", 2.0, 0.05, 4.4),
            floor(4.4, "rect", "shutter", 1.2, 0.5, 3.0, crown="arc", balcony="each"),
        ], parapet_m=1.0, plinth_m=0.6, pilasters=True),
        "jp_franciscan_side": style(FRANCISCAN, 3.6, [
            floor(4.6, "rect", "shutter", 1.0, 1.4, 3.2),
            floor(4.0, "rect", "shutter", 1.0, 1.0, 2.8),
        ], parapet_m=0.5, plinth_m=0.8),
        "jp_franciscan_tower": style(FRANCISCAN, 4.0, [
            floor(5.6, "rect", "door", 1.4, 0.05, 3.6), floor(4.4, "rect", "shutter", 1.0, 1.0, 2.8),
            floor(4.0), floor(5.0, "arch", "void", 1.5, 0.8, 3.8),
        ], parapet_m=0.8, plinth_m=0.6, pilasters=True),
        "jp_cathedral_front": style(CATHEDRAL, 4.0, [
            floor(6.4, "arch", "door", 2.2, 0.05, 5.0),
            floor(5.6, "arch", "glass", 1.7, 1.0, 4.4, balcony="each"),
        ], parapet_m=1.2, plinth_m=0.8, pilasters=True),
        "jp_cathedral_side": style(CATHEDRAL, 4.2, [
            floor(6.4, "arch", "shutter", 1.4, 1.6, 4.4), floor(5.6, "arch", "glass", 1.3, 1.0, 3.6),
        ], parapet_m=0.6, plinth_m=0.8, pilasters=True),
        "jp_cathedral_tower": style(CATHEDRAL, 5.0, [
            floor(6.4, "arch", "door", 1.8, 0.05, 4.6), floor(5.6, "arch", "glass", 1.4, 1.0, 4.2),
            floor(5.4), floor(5.0, "arch", "void", 1.6, 0.9, 3.9),
        ], parapet_m=1.0, plinth_m=0.8, pilasters=True, balustrade=True),
        "jp_globe": style(GLOBE, 3.2, [
            floor(4.6, "rect", "door", 1.5, 0.05, 3.6),
            floor(4.4, "rect", "shutter", 1.4, 0.4, 3.4, balcony="each"),
        ], parapet_m=1.6, plinth_m=0.9, pilasters=True, balustrade=True),
        "jp_palace": style(PALACE, 2.6, [
            floor(4.4, "rect", "glass", 1.9, 0.1, 3.4),
            floor(3.4, "rect", "glass", 1.1, 0.8, 2.6, balcony="each"),
            floor(3.4, "rect", "glass", 1.1, 0.8, 2.6),
            floor(3.4, "rect", "glass", 1.1, 0.8, 2.6, crown="arc"),
        ], parapet_m=0.9, plinth_m=0.6, pilasters=True),
        "jp_flat": style(STONE, 4.0, [floor(1.0)], cornices=False, parapet_m=0.0, plinth_m=0.0),
        "jp_cross": style(STONE, 4.0, [floor(4.0)], cornices=False, parapet_m=0.0),
        "jp_lighthouse_white": style(WHITE, 4.0, [floor(4.0)], cornices=False, parapet_m=0.0),
        "jp_lighthouse_black": style(BLACK, 4.0, [floor(4.0)], cornices=False, parapet_m=0.0),
    }


def franciscan() -> dict:
    return {
        "style": "jp_franciscan_side",
        "fronts": [{"toward": FRANCISCAN_FRONT, "spread": 40, "style": "jp_franciscan_front"}],
        "height_m": 10.5,
        "roof": CLAY_ROOF,
        "roof_kind": "hip",
        "pediments": [{"toward": FRANCISCAN_FRONT, "width_m": 9.0, "rise_m": 3.6, "finial_m": 1.6}],
        "towers": [{"toward": FRANCISCAN_FRONT, "offset_m": -13.0, "width_m": 5.6, "height_m": 20.0,
                    "style": "jp_franciscan_tower", "dome": TILE_DOME}],
    }


def cathedral() -> dict:
    towers = [{"toward": CATHEDRAL_FRONT, "offset_m": offset, "width_m": 5.2, "height_m": 24.0,
               "style": "jp_cathedral_tower", "dome": SPIRE} for offset in (-9.0, 9.0)]
    return {
        "style": "jp_cathedral_side",
        "fronts": [{"toward": CATHEDRAL_FRONT, "spread": 40, "style": "jp_cathedral_front"}],
        "height_m": 13.6,
        "roof": CLAY_ROOF,
        "roof_kind": "gable",
        "pediments": [{"toward": CATHEDRAL_FRONT, "width_m": 11.0, "rise_m": 6.0, "is_curved": True,
                       "finial_m": 1.8}],
        "towers": towers,
    }


ADRO_FALSE_FOOTPRINTS = (
    "e1b7f3da-5db6-4340-a74c-479b49efca79", "35cdd760-308d-44ff-af32-518e5b4712b4",
    "45e37ff0-c308-48f3-bd24-7f2b496c6dec",
)
CROSS_PARTS = {"base": (0.0, 1.2), "plinth": (1.2, 2.4), "shaft": (2.4, 7.4), "arm": (5.8, 6.3)}


def cross() -> dict:
    return {f"joao_pessoa:cruzeiro_{name}": {"style": "jp_cross", "from_m": low, "height_m": high, "roof": "#5d564b"}
            for name, (low, high) in CROSS_PARTS.items()}


def flattened() -> dict:
    return {identifier: {"style": "jp_flat", "height_m": 0.02, "roof": "#9a958b"}
            for identifier in ADRO_FALSE_FOOTPRINTS}


def buildings() -> dict:
    paints = list(ANTENOR_PAINTS)
    houses = {identifier: {"style": f"jp_house_{paints[index % len(paints)]}", "height_m": 9.0, "roof": CLAY_ROOF,
                           "roof_kind": "hip"} for index, identifier in enumerate(ANTENOR_HOUSES)}
    return houses | cross() | flattened() | {
        "7a5f0494-e94e-4a1c-b58e-2ded7a5f4bbe": franciscan(),
        "628b1c2f-d6c7-46e5-8c5c-10bbad66539c": cathedral(),
        "be68e0dd-5b5b-4a0e-b245-34c504e91970": {"style": "jp_globe", "height_m": 10.6, "roof": CLAY_ROOF,
                                                 "roof_kind": "hip"},
        "130cb43d-a0e7-4d5d-8d67-24fcb8a584f4": {"style": "jp_palace", "height_m": 15.5, "roof": CLAY_ROOF},
        "a00caf68-6e15-446d-b8b7-0f3a7fd3e570": {"style": "jp_lighthouse_white", "height_m": 3.8, "roof": "#efefea"},
        FAROL_BLACK_ID: {"style": "jp_lighthouse_black", "from_m": 3.8, "height_m": 9.5, "roof": "#1c1c1e"},
        FAROL_WHITE_ID: {"style": "jp_lighthouse_white", "from_m": 9.5, "height_m": 18.5, "roof": SLAB_ROOF},
    }
