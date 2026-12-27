import json
import os
from pathlib import Path

PIPELINES = Path(__file__).resolve().parent
ROOT = PIPELINES.parent
DATA = Path(os.environ.get("EARTH_DATA") or ROOT / "data")
REFERENCE = Path(os.environ.get("EARTH_REFERENCE_DATA") or DATA)
CAPITALS_FILE = PIPELINES / "capitals.json"
TOWN_HALF_DEGREES = 0.035


def read_cities() -> dict:
    return json.loads(CAPITALS_FILE.read_text(encoding="utf-8"))


def inland_cities() -> dict:
    return {name: city for name, city in read_cities().items() if city.get("inland") is True}


def detailed_cities() -> dict:
    return {name: city for name, city in read_cities().items() if city.get("inland") or city.get("detailed")}


def city_of(name: str) -> dict:
    return read_cities()[name]


def bounds_of(name: str) -> tuple[float, float, float, float]:
    return tuple(city_of(name)["bounds"])


def detail_bounds_of(name: str) -> tuple[float, float, float, float]:
    city = city_of(name)
    if "detail" in city:
        return tuple(city["detail"])
    west, south, east, north = city["bounds"]
    longitude, latitude = city.get("centre", ((west + east) / 2, (south + north) / 2))
    return (
        max(west, longitude - TOWN_HALF_DEGREES),
        max(south, latitude - TOWN_HALF_DEGREES),
        min(east, longitude + TOWN_HALF_DEGREES),
        min(north, latitude + TOWN_HALF_DEGREES),
    )


def save_city(name: str, city: dict) -> None:
    cities = read_cities()
    cities[name] = city
    body = ",\n".join(f"  {json.dumps(key)}: {json.dumps(value)}" for key, value in cities.items())
    CAPITALS_FILE.write_text("{\n" + body + "\n}\n", encoding="utf-8")
