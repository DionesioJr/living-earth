import csv
import math
from collections import defaultdict
from dataclasses import dataclass, field

from objects import number

SAME_POST_M = 1.5
SPOTLIGHT_W = 60.0
SKIPPED_LUMINAIRES = {"PAREDE", "ARANDELA", "PISO DECORATIVO", "RGB", "RGB PROJETOR"}
ARM_POLES = {"POSTE GIRAFA", "POSTE GIRAFA DUPLO", "POSTE CURIA", "PONTA DE BRAÇO", "GIRAFA"}
TWIN_POLES = {"POSTE GIRAFA DUPLO"}
ORNAMENTAL = {"LAMPIÃO": "lantern", "BRAÇO ORNAMENTAL": "lantern", "LUMINARIA ORNAMENTAL": "lantern",
              "GLOBO": "globe"}
OVERHEAD_POLES = {"POSTE COMUM", "POSTE CIRCULAR", "POSTE DE CONCRETO", "POSTE MADEIRA", "CIRCULAR"}
MEDIAN_LUMINAIRE = "CANTEIRO CENTRAL"
SPORTS_PLACES = {"Campo Futebol", "Quadra", "Quadra Esporte"}
TOWER_HEADS = 3
OPEN_PLACES = {"Praça", "Parque", "Campo Futebol", "Quadra", "Quadra Esporte", "Largo"}


@dataclass(eq=False)
class Post:
    point: tuple[float, float]
    identity: str
    address: str
    district: str
    place: str
    circuit: str
    order: int | None
    luminaires: set = field(default_factory=set)
    poles: set = field(default_factory=set)
    heads: int = 1
    final: tuple[float, float] | None = None
    heading: float = 0.0
    median: bool = False

    @property
    def spotlight_only(self) -> bool:
        return all(kind == "REFLETOR" for kind, _ in self.luminaires)

    @property
    def kind(self) -> str:
        names = {kind for kind, _ in self.luminaires}
        for name, kind in ORNAMENTAL.items():
            if name in names:
                return kind
        if "PÉTALA" in names:
            return "petal"
        if self.spotlight_only and (self.place in SPORTS_PLACES or self.heads >= TOWER_HEADS):
            return "floodlight"
        if self.median and (self.heads > 1 or MEDIAN_LUMINAIRE in names or self.poles & TWIN_POLES):
            return "twin_arm"
        return "arm" if self.poles & ARM_POLES else "lamp"

    @property
    def overhead(self) -> bool:
        return bool(self.poles & OVERHEAD_POLES) and self.district != "Recife" and self.kind in ("lamp", "arm")


def integer(text: str) -> int | None:
    return int(text) if text.strip().isdigit() else None


def read_rows(path, projection):
    with path.open(encoding="utf-8-sig", newline="") as content:
        for row in csv.DictReader(content, delimiter=";"):
            try:
                point = projection.metres(number(row["longitude"]), number(row["latitude"]))
            except ValueError:
                continue
            if row["tipo_lampa"] != "DESATIVADO" and row["tipo_lumin"] not in SKIPPED_LUMINAIRES \
                    and row["tipo_de_po"] != "PAREDE":
                yield point, row


def power_of(text: str) -> float:
    try:
        return number(text or "0")
    except ValueError:
        return 0.0


def read_posts(path, projection) -> list[Post]:
    cells = defaultdict(list)
    posts = []
    for point, row in read_rows(path, projection):
        column, line = math.floor(point[0] / SAME_POST_M), math.floor(point[1] / SAME_POST_M)
        near = (post for dx in (-1, 0, 1) for dy in (-1, 0, 1) for post in cells.get((column + dx, line + dy), ()))
        post = next((post for post in near if math.dist(post.point, point) <= SAME_POST_M), None)
        if post is None:
            post = Post(point, row["id_ponto"], row["endereco"], row["bairro"], row["localizaca"],
                        row["barrament0"], integer(row["sequencia"]))
            cells[column, line].append(post)
            posts.append(post)
        post.luminaires.add((row["tipo_lumin"], power_of(row["potencia"])))
        post.poles.add(row["tipo_de_po"])
        post.heads = max(post.heads, integer(row["qtde"]) or 1)
    return [post for post in posts
            if not (post.spotlight_only and max(power for _, power in post.luminaires) <= SPOTLIGHT_W)]
