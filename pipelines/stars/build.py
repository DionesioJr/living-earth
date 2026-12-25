# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import csv
import gzip
import json
import shutil
import struct
import zlib

from sources import CATALOG, FAINTEST_MAGNITUDE, METADATA, MISSING_COLOR, OUTPUT, RECORD

MILLIARCSECONDS_PER_DEGREE = 3_600_000
SUN_ID = "0"


def record(row: dict[str, str]) -> tuple[int, ...]:
    return (
        round(float(row["ra"]) * 15 * MILLIARCSECONDS_PER_DEGREE),
        round(float(row["dec"]) * MILLIARCSECONDS_PER_DEGREE),
        round(float(row["pmra"] or 0)),
        round(float(row["pmdec"] or 0)),
        round(float(row["mag"]) * 1000),
        round(float(row["ci"]) * 1000) if row["ci"] else MISSING_COLOR,
    )


def read_stars() -> list[tuple[int, ...]]:
    with gzip.open(CATALOG, "rt", encoding="utf-8", newline="") as lines:
        stars = [
            record(row)
            for row in csv.DictReader(lines)
            if row["id"] != SUN_ID and row["mag"] and float(row["mag"]) <= FAINTEST_MAGNITUDE
        ]
    return sorted(stars, key=lambda star: star[4])


def main() -> None:
    stars = read_stars()
    building = OUTPUT.with_name("stars.partial")
    shutil.rmtree(building, ignore_errors=True)
    building.mkdir(parents=True)
    raw = b"".join(struct.pack(RECORD, *star) for star in stars)
    (building / "stars.bin").write_bytes(zlib.compress(raw, 9))
    metadata = METADATA | {
        "count": len(stars),
        "faintest_magnitude": FAINTEST_MAGNITUDE,
        "equinox": "J2000.0",
        "epoch": "J2000.0",
        "file": "stars.bin",
        "encoding": "zlib-star-i32x4-i16x2-le",
        "fields": [
            "right_ascension_mas",
            "declination_mas",
            "proper_motion_right_ascension_mas_per_year",
            "proper_motion_declination_mas_per_year",
            "visual_magnitude_millimag",
            "color_index_b_v_millimag",
        ],
        "missing_color": MISSING_COLOR,
    }
    text = json.dumps(metadata, ensure_ascii=False, indent=2) + "\n"
    (building / "metadata.json").write_text(text, encoding="utf-8")
    if OUTPUT.exists():
        shutil.rmtree(OUTPUT)
    building.rename(OUTPUT)
    print(f"{len(stars)} estrelas em {OUTPUT}")


if __name__ == "__main__":
    main()
