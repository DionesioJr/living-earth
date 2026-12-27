from facade_descriptions import dome, floor, part, style

ATTRIBUTION = (
    "Prédios e marcos de Aracaju descritos a partir de fotos do Wikimedia Commons: Catedral Metropolitana, "
    "Ponte do Imperador e Mercado Antônio Franco, de Paul R. Burley (CC BY-SA 4.0 e CC0); Palácio Olímpio Campos, "
    "de Paul R. Burley (CC BY-SA 4.0); Arcos da Orla, de Tito Garcez (domínio público), Paulo JC Nogueira "
    "(CC BY-SA 3.0) e Ajmcbarreto (CC BY-SA 4.0); igreja da Colina do Santo Antônio (CC BY-SA 4.0). Cores e "
    "medidas estimadas pelas fotos. Contornos: Overture Maps Foundation e © colaboradores do OpenStreetMap (ODbL)"
)

PHOTOS = [
    "Catedral Metropolitana de Aracaju três torres.jpg",
    "Catedral Metropolitana de Aracaju 20220411-8880.jpg",
    "Palácio Olímpio Campos Aracaju Sergipe 2017-7248.jpg",
    "Ponte do Imperador Aracaju 20220411-9094.jpg",
    "Mercado Municipal Antônio Franco Aracaju Sergipe 20220411-8827.jpg",
    "Arcos da Orla.jpg",
    "Arcos da Orla - Aracaju - Sergipe - panoramio.jpg",
    "Igreja da Colina de Santo Antônio.jpg",
]

CATHEDRAL = "cbe20f9a-097d-48fb-aed2-132a505bb0cb"
HILL_CHURCH = "0e79d31f-5c12-4e04-a6ff-9df62a0d8217"
PALACE = "57e20fb1-6c66-4128-8de5-4f7f8a16a3fa"
CRAFT_MARKET = "8c12c7f1-ac1c-4918-b686-0362a539a3b9"

WHITE = dict(wall="#e9e8e4", trim="#f6f5f1", frame="#8d8a84", plinth="#b9b7b0", rail="#d8d6d0")
CREAM = dict(wall="#e2d9c6", trim="#f5f2ea", frame="#e9e6dc", plinth="#c2b9a4", rail="#d8d4c8")
PALACE_PAINT = dict(wall="#dddcdc", trim="#e6dcbd", frame="#efe4b8", plinth="#8f8e8c", rail="#e9e4d4")
MARKET = dict(wall="#e8b84a", trim="#f1ede2", frame="#5e2522", plinth="#b99236", rail="#d9d6cc")

SLATE = "#2b2a2e"
SPIRE_WHITE = "#e6e1d3"
CLAY_ROOF = "#a2553b"
SLAB_ROOF = "#8f8d87"
ARCH_BLUE = "#3a35a6"
PIER_WHITE = "#eeece6"

HIDDEN_CAP = dome("round", SLATE, "#e9e8e4", 0.2)


def flat(color: str, rail: str = "#d8d6d0") -> dict:
    return part(dict(wall=color, trim=color, frame=color, plinth=color, rail=rail)) | {
        "cornices": False, "parapet_m": 0.0, "floors": [floor(40.0)]}


def styles() -> dict:
    return {
        "aju_cathedral": style(WHITE, 3.2, [
            floor(5.6, "arch", "door", 1.7, 0.1, 4.8),
            floor(5.0, "arch", "glass", 1.3, 0.8, 4.2),
        ], parapet_m=0.9, plinth_m=0.8, pilasters=True),
        "aju_cathedral_tower": style(WHITE, 5.6, [
            floor(6.0, "arch", "door", 2.0, 0.1, 5.0),
            floor(5.6, "arch", "glass", 1.6, 1.0, 4.4),
            floor(4.0, "none"),
            floor(5.6, "arch", "grille", 1.7, 0.7, 4.3),
        ], parapet_m=0.6, plinth_m=0.8, pilasters=True),
        "aju_hill_church": style(CREAM, 3.2, [
            floor(5.2, "arch", "glass", 1.5, 1.0, 4.0),
            floor(4.4, "arch", "glass", 1.3, 0.8, 3.4),
        ], parapet_m=0.8, plinth_m=0.6, pilasters=True),
        "aju_hill_tower": style(CREAM, 4.4, [
            floor(5.2, "arch", "door", 1.8, 0.1, 4.6),
            floor(4.4, "arch", "glass", 1.4, 0.8, 3.6),
            floor(3.4, "none"),
            floor(5.0, "arch", "grille", 1.4, 0.6, 4.2),
        ], parapet_m=0.4, plinth_m=0.6, pilasters=True),
        "aju_palace": style(PALACE_PAINT, 3.6, [
            floor(5.6, "rect", "shutter", 1.3, 1.1, 4.2),
            floor(5.4, "arch", "glass", 1.3, 0.7, 4.3),
        ], parapet_m=1.6, plinth_m=1.0, pilasters=True),
        "aju_market": style(MARKET, 3.4, [
            floor(4.6, "arch", "door", 1.9, 0.05, 3.9),
            floor(4.0, "arch", "shutter", 1.5, 0.5, 3.3),
        ], parapet_m=1.2, plinth_m=0.5, pilasters=True, balustrade=True),
        "aju_slate": flat(SLATE),
        "aju_spire_white": flat(SPIRE_WHITE),
        "aju_arch": flat(ARCH_BLUE),
        "aju_pier": flat(PIER_WHITE),
    }


def tower(toward: float, offset: float, width: float, height: float, name: str) -> dict:
    return {"toward": toward, "offset_m": offset, "width_m": width, "height_m": height, "style": name,
            "dome": HIDDEN_CAP}


CATHEDRAL_TOWERS = {"toward": 90.0, "offsets": (-8.2, 8.2), "width": 6.2, "height": 22.0, "spire": 11.0}
HILL_TOWER = {"toward": 150.0, "offsets": (0.0,), "width": 4.6, "height": 18.0, "spire": 7.5}


def buildings() -> dict:
    return {
        CATHEDRAL: {
            "style": "aju_cathedral", "height_m": 12.5, "roof": "#9b5a44", "roof_kind": "gable",
            "pediments": [{"toward": 90.0, "width_m": 10.0, "rise_m": 4.6, "finial_m": 1.6}],
            "towers": [tower(90.0, offset, CATHEDRAL_TOWERS["width"], CATHEDRAL_TOWERS["height"],
                             "aju_cathedral_tower") for offset in CATHEDRAL_TOWERS["offsets"]],
        },
        HILL_CHURCH: {
            "style": "aju_hill_church", "height_m": 10.5, "roof": CLAY_ROOF, "roof_kind": "gable",
            "towers": [tower(150.0, 0.0, HILL_TOWER["width"], HILL_TOWER["height"], "aju_hill_tower")],
        },
        PALACE: {"style": "aju_palace", "height_m": 12.2, "roof": SLAB_ROOF},
        CRAFT_MARKET: {"style": "aju_market", "height_m": 8.8, "roof": CLAY_ROOF, "roof_kind": "hip"},
    }
