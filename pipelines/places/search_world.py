import json
import zlib
from collections.abc import Iterator

import search_geonames
from search_records import Neighbours, normalize, record
from search_sources import CITIES, COUNTRY_INFO, STATE_CODES, TERRITORIES, TILES

GONE = {"PPLH", "PPLQ", "PPLW", "PPLCH"}
SETTLEMENTS = {"capital", "city", "town"}
WATERS = {"sea", "gulf", "bay", "strait", "lagoon", "fjord"}
SAME_TOWN_KM = 25


def read_tiles() -> Iterator[dict]:
    for path in sorted(TILES.glob("[0-9]*/*/*.bin")):
        yield from json.loads(zlib.decompress(path.read_bytes()))["places"]


def read_territories() -> dict[str, str]:
    content = json.loads(TERRITORIES.read_text(encoding="utf-8"))
    return content["main"]["pt"]["localeDisplayNames"]["territories"]


def read_english_countries() -> dict[str, str]:
    rows = (line.split("\t") for line in COUNTRY_INFO.read_text(encoding="utf-8").splitlines())
    return {row[0]: row[4] for row in rows if not row[0].startswith("#")}


class World:
    def __init__(self):
        self.tiles = list(read_tiles())
        self.countries = read_territories()
        self.english = read_english_countries()
        self.states = self.read_states()

    def read_states(self) -> dict[str, str]:
        portuguese = {
            (place["country"], normalize(place["name"])): place["name"]
            for place in self.tiles
            if place["kind"] == "state"
        }
        states = {}
        for line in STATE_CODES.read_text(encoding="utf-8").splitlines():
            code, name, plain, _ = line.split("\t")
            country = code.split(".")[0]
            found = portuguese.get((country, normalize(name))) or portuguese.get((country, normalize(plain)))
            states[code] = found or name
        return states

    def record(self, place: dict, state: str | None = None, aliases: tuple[str, ...] = ()) -> dict:
        kind, country = place["kind"], place["country"]
        country_name = self.countries.get(country) or self.english.get(country) or ""
        if kind in ("country", "territory", "continent"):
            where, aliases = "", (*aliases, self.english.get(country, ""))
        else:
            where = ", ".join(filter(None, (state, country_name)))
        return record(
            place["name"],
            where,
            kind,
            place["point"],
            population=place.get("population") or 0,
            country=country,
            aliases=aliases,
            context=(country_name, self.english.get(country, "")),
            rank=place.get("rank", 12),
        )


def tile_kind(kind: str) -> str:
    if kind in SETTLEMENTS:
        return "city"
    return "sea" if kind in WATERS else kind


def read_world() -> list[dict]:
    world = World()
    known = {place["id"]: place for place in world.tiles if place["kind"] in SETTLEMENTS}
    records, near = [], Neighbours()
    for row in search_geonames.read_rows(CITIES):
        if row["country"] == "BR" or row["code"] in GONE:
            continue
        tile = known.pop(row["id"], None)
        place = {
            "name": tile["name"] if tile else row["name"],
            "kind": "neighbourhood" if row["code"] == "PPLX" else "city",
            "point": tile["point"] if tile else row["point"],
            "population": row["population"] or (tile and tile["population"]),
            "country": row["country"],
        }
        state = world.states.get(f"{row['country']}.{row['state']}")
        records.append(world.record(place, state, (row["name"], row["ascii"])))
        near.add(place["name"], place["point"])
    for place in world.tiles:
        kind, country = place["kind"], place["country"]
        if kind in SETTLEMENTS:
            is_repeated = place["id"] not in known or near.has(place["name"], place["point"], SAME_TOWN_KM)
            if country == "BR" or is_repeated:
                continue
        records.append(world.record(place | {"kind": tile_kind(kind)}))
    return records
