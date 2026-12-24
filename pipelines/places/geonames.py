import zipfile
from collections.abc import Iterator
from datetime import date

from names import AlternateNames, Labels, first_name, is_latin, read_territories, read_zone_cities
from sources import CITIES

LUSOPHONE_COUNTRIES = {"BR", "PT", "AO", "MZ", "CV", "GW", "ST"}
EXCLUDED_CODES = {"PPLX", "PPLH", "PPLQ", "PPLW", "PPLCH"}
CAPITAL_CODE = "PPLC"
REGIONAL_CAPITAL_CODE = "PPLA"


def read_timestamp() -> str:
    with zipfile.ZipFile(CITIES) as archive:
        return date(*archive.getinfo("cities5000.txt").date_time[:3]).isoformat()


def read_rows() -> Iterator[dict]:
    with zipfile.ZipFile(CITIES) as archive, archive.open("cities5000.txt") as lines:
        for line in lines:
            row = line.decode().rstrip("\n").split("\t")
            yield {
                "id": int(row[0]),
                "name": row[1],
                "ascii": row[2],
                "alternates": row[3],
                "point": (float(row[5]), float(row[4])),
                "code": row[7],
                "country": row[8] or None,
                "population": int(row[14]) or None,
                "zone": row[17],
            }


def is_excluded(row: dict) -> bool:
    return row["code"] in EXCLUDED_CODES or "://" in row["name"]


def read_excluded_ids() -> set[int]:
    return {row["id"] for row in read_rows() if is_excluded(row)}


def read_city_zones() -> dict[tuple[str, str], str]:
    territories = set(read_territories().values())
    names = {}
    for zone, name in read_zone_cities().items():
        if name not in territories:
            city = zone.rsplit("/", 1)[-1].replace("_", " ")
            names[zone, f"{city} City"] = names[zone, city] = name
    return names


def read_cities() -> Iterator[dict]:
    zone_names, labels, alternates = read_city_zones(), Labels(), AlternateNames()
    for row in read_rows():
        if is_excluded(row):
            continue
        feature = row["id"]
        row["wikidata"] = alternates.wikidata.get(feature)
        if not is_latin(row["name"]):
            row["name"] = row["ascii"]
        native = row["name"] if row["country"] in LUSOPHONE_COUNTRIES else None
        row["official"] = zone_names.get((row["zone"], row["ascii"])) or native
        row["brazilian"] = first_name(alternates.brazilian.get(feature), labels.find(row["wikidata"])[0])
        row["portuguese"] = alternates.portuguese.get(feature)
        yield row
