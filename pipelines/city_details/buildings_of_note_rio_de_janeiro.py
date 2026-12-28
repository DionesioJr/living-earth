from facade_descriptions import dome, floor, style

ATTRIBUTION = (
    "Centro do Rio de Janeiro (Theatro Municipal, Candelária, Biblioteca Nacional, Câmara Municipal, Museu de Arte "
    "do Rio): fachadas, cores, cúpulas e torres ilustrativas, descritas à mão por conhecimento do lugar, sem imagem "
    "nem medida de terceiros. Contornos: © colaboradores do OpenStreetMap (ODbL) e Overture Maps Foundation. "
    "Alturas: Instituto Pereira Passos (CC BY 4.0)"
)

PHOTOS = []

THEATRO = dict(wall="#ddd3bf", trim="#f1ebdc", frame="#3d3a34", plinth="#8d857a", rail="#c8bfa8")
CANDELARIA = dict(wall="#cfc9bb", trim="#ece8dd", frame="#5a4a36", plinth="#7d776d", rail="#d6d0c2")
LIBRARY = dict(wall="#d9cfb8", trim="#efe8d6", frame="#4b4a44", plinth="#8a8274", rail="#cfc6ae")
COUNCIL = dict(wall="#d5cdbb", trim="#eee9da", frame="#4a4238", plinth="#7f776a", rail="#cdc4b0")
MAR = dict(wall="#d8c9a6", trim="#efe6cf", frame="#56503f", plinth="#8c8473", rail="#d0c6aa")


def styles() -> dict:
    return {
        "rio_theatro": style(THEATRO, 4.2, [
            floor(6.5, "arch", "door", 2.4, 0.1, 5.4),
            floor(7.5, "arch", "glass", 2.2, 0.6, 6.2, balcony="continuous"),
            floor(5.0, "rect", "glass", 1.6, 0.8, 3.6, crown="triangle"),
        ], parapet_m=1.8, plinth_m=1.6, pilasters=True, balustrade=True, rustication=True),
        "rio_candelaria": style(CANDELARIA, 4.6, [
            floor(8.5, "arch", "door", 2.4, 0.1, 6.2),
            floor(7.0, "rect", "glass", 1.6, 1.2, 5.0, crown="triangle"),
            floor(4.5, "rect", "glass", 1.3, 1.0, 3.0),
        ], parapet_m=1.6, plinth_m=1.4, pilasters=True),
        "rio_candelaria_tower": style(CANDELARIA, 3.6, [
            floor(8.5, "arch", "door", 1.8, 0.1, 5.6),
            floor(7.0, "rect", "glass", 1.3, 1.2, 4.8),
            floor(5.5, "arch", "glass", 1.3, 1.0, 4.0),
            floor(6.5, "arch", "void", 1.8, 1.0, 5.0),
        ], parapet_m=1.4, plinth_m=1.4, pilasters=True, balustrade=True),
        "rio_library": style(LIBRARY, 3.6, [
            floor(5.6, "rect", "glass", 1.5, 1.2, 3.8),
            floor(6.8, "arch", "glass", 1.8, 0.7, 5.4),
            floor(5.2, "rect", "glass", 1.5, 0.8, 3.8, crown="triangle"),
        ], parapet_m=1.5, plinth_m=2.0, pilasters=True, balustrade=True, rustication=True),
        "rio_council": style(COUNCIL, 3.6, [
            floor(5.8, "arch", "door", 1.8, 0.1, 4.6),
            floor(6.4, "arch", "glass", 1.7, 0.7, 5.0, balcony="each"),
            floor(4.6, "rect", "glass", 1.3, 0.8, 3.4),
        ], parapet_m=1.4, plinth_m=1.2, pilasters=True, balustrade=True),
        "rio_mar": style(MAR, 3.4, [
            floor(5.0, "arch", "door", 1.6, 0.1, 4.0),
            floor(4.6, "rect", "glass", 1.4, 0.8, 3.6, crown="triangle"),
            floor(4.4, "arch", "glass", 1.3, 0.8, 3.4),
        ], parapet_m=1.2, plinth_m=1.0, pilasters=True),
    }


def buildings() -> dict:
    tower_cap = dome("bell", "#bdb8ac", "#cfc9bb", 2.6, finial_m=2.5)
    return {
        "25022957-db92-43e2-b2b2-bc152faaf0e3": {
            "style": "rio_theatro", "height_m": 21.0, "roof": "#6f9a82",
            "pediments": [{"toward": 159.0, "width_m": 18.0, "rise_m": 4.5, "is_curved": True, "finial_m": 3.0}],
        },
        "fcf2b61c-5ac1-4f1f-a43a-81d283f3033a": {
            "style": "rio_candelaria", "height_m": 22.0, "roof": "#8d857a", "roof_kind": "gable",
            "pediments": [{"toward": 68.0, "width_m": 16.0, "rise_m": 4.0, "finial_m": 3.0}],
            "towers": [{"toward": 68.0, "offset_m": offset, "width_m": 8.0, "height_m": 40.0,
                        "style": "rio_candelaria_tower", "dome": tower_cap} for offset in (-12.0, 12.0)],
        },
        "03aefa54-dfa1-47a0-ac1e-c7e7e134b351": {
            "style": "rio_library", "height_m": 22.0, "roof": "#8b877c",
            "pediments": [{"toward": 249.0, "width_m": 22.0, "rise_m": 4.0}],
        },
        "b729eb30-1e6e-4c01-9b0f-496ec8314ff0": {
            "style": "rio_council", "height_m": 20.0, "roof": "#7e8085",
            "pediments": [{"toward": 339.0, "width_m": 14.0, "rise_m": 3.0}],
        },
    }
