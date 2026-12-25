# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.2.0", "pyshp==3.2.0"]
# ///
import json
import shutil
import zlib
from collections import Counter
from datetime import date

import search_brazil
import search_geonames
import search_world
from search_sources import BRAZIL, CITIES, INDEX, METADATA, MUNICIPALITIES, OUTPUT

MINIMUM_FREE_BYTES = 6 * 1024**3


def remove_repeated(records: list[dict]) -> list[dict]:
    kept = {}
    for item in sorted(records, key=lambda item: (-item["score"], -item["population"], item["point"])):
        kept.setdefault((item["name"], item["where"], item["kind"]), item)
    return list(kept.values())


def line_of(item: dict) -> str:
    longitude, latitude = item["point"]
    fields = (
        item["name"],
        item["where"],
        item["kind"],
        item["population"],
        round(item["score"] * 100),
        f"{latitude:.5f}",
        f"{longitude:.5f}",
        ";".join(item["keys"]),
        item["context"],
    )
    return "\t".join(str(field).replace("\t", " ") for field in fields)


def metadata_of(records: list[dict]) -> dict:
    cities, brazil = search_geonames.read_date(CITIES), search_geonames.read_date(BRAZIL)
    return {
        "source": "GeoNames cities500 e BR, IBGE, OpenStreetMap, Natural Earth, Unicode CLDR, Wikidata",
        "attribution": "© GeoNames (CC BY 4.0). IBGE. © colaboradores do OpenStreetMap (ODbL)",
        "license": "ODbL-1.0 (inclui dados CC-BY-4.0 do GeoNames)",
        "encoding": "zlib-tsv",
        "generated": date.today().isoformat(),
        "place_count": len(records),
        "kinds": dict(Counter(item["kind"] for item in records).most_common()),
        "sources": [
            {"name": "GeoNames cities500", "license": "CC-BY-4.0", "data_timestamp": cities},
            {"name": "GeoNames BR", "license": "CC-BY-4.0", "data_timestamp": brazil},
            {
                "name": "IBGE localidades e malhas",
                "license": "Dados públicos, com citação da fonte",
                "data_timestamp": date.fromtimestamp(MUNICIPALITIES.stat().st_mtime).isoformat(),
            },
            {"name": "OpenStreetMap", "license": "ODbL-1.0", "data_timestamp": search_brazil.read_extract_date()},
            {"name": "data/places (Natural Earth, GeoNames, CLDR, Wikidata)", "license": "CC-BY-4.0"},
        ],
    }


def main() -> None:
    OUTPUT.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(OUTPUT).free < MINIMUM_FREE_BYTES:
        raise SystemExit("Menos de 6 GB livres no disco. Nada foi gerado.")
    records = remove_repeated([*search_brazil.read_brazil(), *search_world.read_world()])
    text = "\n".join(map(line_of, records)) + "\n"
    METADATA.unlink(missing_ok=True)
    INDEX.write_bytes(zlib.compress(text.encode(), 9))
    metadata = metadata_of(records)
    METADATA.write_text(json.dumps(metadata, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"{len(records)} lugares, {INDEX.stat().st_size / 1e6:.2f} MB ({len(text.encode()) / 1e6:.1f} MB abertos)")
    for kind, total in metadata["kinds"].items():
        print(f"  {kind}: {total}")


if __name__ == "__main__":
    main()
