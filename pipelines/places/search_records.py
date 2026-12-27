import math
import unicodedata
from collections import defaultdict
from functools import lru_cache

from geography import Point, distance_km

PLAIN_LETTERS = str.maketrans(
    {"ø": "o", "ł": "l", "đ": "d", "ð": "d", "æ": "ae", "œ": "oe", "þ": "th", "ı": "i"}
)
BRAZIL_BONUS = 0.6
WEIGHTS = {
    "continent": 9.0,
    "country": 8.5,
    "ocean": 8.0,
    "state": 6.0,
    "territory": 6.0,
    "sea": 5.5,
    "island": 3.0,
    "peak": 2.6,
    "beach": 2.7,
    "neighbourhood": 2.8,
    "locality": 2.0,
    "station": 1.0,
    "bay": 2.2,
    "airport": 2.3,
    "park": 1.8,
}


ASCII_PLAIN = {code: chr(code).lower() if chr(code).isalnum() else " " for code in range(128)}


@lru_cache(maxsize=1 << 17)
def normalize(text: str) -> str:
    if text.isascii():
        return " ".join(text.translate(ASCII_PLAIN).split())
    decomposed = unicodedata.normalize("NFKD", text.casefold().translate(PLAIN_LETTERS))
    letters = (c if c.isalnum() else " " for c in decomposed if not unicodedata.combining(c))
    return " ".join("".join(letters).split())


def score(kind: str, population: int, country: str | None, rank: int = 12) -> float:
    if kind in ("city", "village"):
        weight = math.log10(population + 100)
    else:
        weight = WEIGHTS[kind]
        if kind == "neighbourhood":
            weight += 0.2 * math.log10(population + 1)
        if kind in ("island", "peak"):
            weight += max(0, 12 - rank) * 0.1
    return weight + (BRAZIL_BONUS if country == "BR" else 0.0)


def record(
    name: str,
    where: str,
    kind: str,
    point: Point,
    population: int = 0,
    country: str | None = None,
    aliases: tuple[str, ...] = (),
    context: tuple[str, ...] = (),
    rank: int = 12,
) -> dict:
    keys = dict.fromkeys(filter(None, map(normalize, (name, *aliases))))
    return {
        "name": " ".join(name.split()),
        "where": where,
        "kind": kind,
        "population": population,
        "point": tuple(point),
        "score": score(kind, population, country, rank),
        "keys": list(keys),
        "context": " ".join(dict.fromkeys(normalize(" ".join((where, *context))).split())),
    }


class Neighbours:
    def __init__(self):
        self.cells = defaultdict(list)

    def add(self, name: str, point: Point) -> None:
        self.cells[normalize(name), math.floor(point[0]), math.floor(point[1])].append(point)

    def has(self, name: str, point: Point, limit_km: float) -> bool:
        key = normalize(name)
        column, row = math.floor(point[0]), math.floor(point[1])
        return any(
            distance_km(point, other) <= limit_km
            for x in (column - 1, column, column + 1)
            for y in (row - 1, row, row + 1)
            for other in self.cells.get((key, x, y), ())
        )
