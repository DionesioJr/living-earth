import csv
import gzip
import json
import re
import unicodedata
from collections import defaultdict
from collections.abc import Iterable

from sources import ALTERNATE_NAMES, CLDR_TERRITORIES, CLDR_ZONES, WIKIDATA_LABELS

SHORTER_TERRITORIES = {"CD": "-alt-variant", "HK": "-alt-short", "MO": "-alt-short", "PS": "-alt-short"}
MISTYPED = re.compile(r"[a-z]\.[a-z]")
QUALIFIER = re.compile(r"\s*\([^)]*\)$")


def normalize(name: str) -> str:
    decomposed = unicodedata.normalize("NFKD", name.casefold())
    return "".join(character for character in decomposed if character.isalnum())


def clean(name: str | None) -> str | None:
    name = QUALIFIER.sub("", " ".join((name or "").split()))
    return name[0].upper() + name[1:] if name else None


def first_name(*names: str | None) -> str | None:
    return next(filter(None, map(clean, names)), None)


def drop_region(label: str | None) -> str | None:
    head, _, tail = (label or "").partition(", ")
    return label if " e " in tail or "." in tail else head or None


def is_latin(name: str) -> bool:
    return all(
        unicodedata.name(character, "").startswith(("LATIN", "MODIFIER"))
        for character in name
        if character.isalpha()
    )


def read_territories() -> dict[str, str]:
    names = json.loads(CLDR_TERRITORIES.read_text())["main"]["pt"]["localeDisplayNames"]["territories"]
    shorter = {code: names[f"{code}{suffix}"] for code, suffix in SHORTER_TERRITORIES.items()}
    return {code: clean(name) for code, name in (names | shorter).items()}


def read_zone_cities() -> dict[str, str]:
    zones = json.loads(CLDR_ZONES.read_text())["main"]["pt"]["dates"]["timeZoneNames"]["zone"]
    cities = {}

    def collect(path: str, node: dict) -> None:
        if "exemplarCity" in node:
            cities[path] = node["exemplarCity"]
            return
        for key, child in node.items():
            if isinstance(child, dict):
                collect(f"{path}/{key}" if path else key, child)

    collect("", zones)
    return cities


class Labels:
    def __init__(self):
        with gzip.open(WIKIDATA_LABELS, "rt", encoding="utf-8") as source:
            self.labels = json.load(source)

    def find(self, identifier: str | None) -> tuple[str | None, str | None]:
        label = self.labels.get(identifier, {})
        return drop_region(label.get("pt-br")), drop_region(label.get("pt"))


def shared_identifiers(records: Iterable[dict]) -> set[str]:
    names = defaultdict(set)
    for record in records:
        names[record["wikidataid"]].add(record["name_pt"])
    return {identifier for identifier, values in names.items() if len(values) > 1}


class AlternateNames:
    def __init__(self):
        self.brazilian = {}
        self.portuguese = {}
        self.wikidata = {}
        preferred = set()
        with gzip.open(ALTERNATE_NAMES, "rt", encoding="utf-8", newline="") as source:
            for row in csv.reader(source, delimiter="\t", quoting=csv.QUOTE_NONE):
                feature, language, name = int(row[1]), row[2], row[3]
                if language == "wkdt":
                    self.wikidata[feature] = name
                    continue
                is_preferred, _, is_colloquial, is_historic = (value == "1" for value in row[4:8])
                if is_colloquial or is_historic or MISTYPED.search(name):
                    continue
                names = self.brazilian if language == "pt-BR" else self.portuguese
                key = language, feature
                if feature not in names or (is_preferred and key not in preferred):
                    names[feature] = name
                if is_preferred:
                    preferred.add(key)
