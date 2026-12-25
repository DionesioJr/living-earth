import io
import zipfile
from collections.abc import Iterator
from datetime import date
from pathlib import Path

from names import is_latin


def read_rows(path: Path) -> Iterator[dict]:
    with zipfile.ZipFile(path) as archive, archive.open(f"{path.stem}.txt") as content:
        for line in io.TextIOWrapper(content, encoding="utf-8", newline="\n"):
            row = line.rstrip("\n").split("\t")
            yield {
                "id": int(row[0]),
                "name": row[1] if is_latin(row[1]) else row[2],
                "ascii": row[2],
                "point": (round(float(row[5]), 5), round(float(row[4]), 5)),
                "class": row[6],
                "code": row[7],
                "country": row[8],
                "state": row[10],
                "county": row[11],
                "population": int(row[14] or 0),
            }


def read_date(path: Path) -> str:
    with zipfile.ZipFile(path) as archive:
        return date(*archive.getinfo(f"{path.stem}.txt").date_time[:3]).isoformat()
