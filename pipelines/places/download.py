# /// script
# requires-python = ">=3.11"
# dependencies = ["pyshp==3.2.0"]
# ///
import argparse
import gzip
import io
import json
import shutil
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from collections.abc import Callable
from pathlib import Path

import natural_earth
from sources import (
    ALTERNATE_NAMES,
    CITIES,
    CLDR_TERRITORIES,
    CLDR_TERRITORIES_URL,
    CLDR_ZONES,
    CLDR_ZONES_URL,
    GEONAMES_URL,
    NATURAL_EARTH_LAYERS,
    NATURAL_EARTH_URL,
    WIKIDATA_LABELS,
    WIKIDATA_URL,
    natural_earth_path,
)

CLIENT = "earth-places-pipeline/1.0"
BLOCK_BYTES = 8 * 1024 * 1024
MINIMUM_FREE_BYTES = 4 * 1024**3
PORTUGUESE = {b"pt", b"pt-BR"}
WIKIDATA_BATCH = 1000
ATTEMPTS = 4
RETRY_SECONDS = 30
BUSY_STATUSES = (429, 500, 502, 503, 504)


def open_url(url: str, headers: dict[str, str] | None = None):
    request = urllib.request.Request(url, headers={"User-Agent": CLIENT} | (headers or {}))
    return urllib.request.urlopen(request, timeout=120)


class RemoteFile(io.RawIOBase):
    def __init__(self, url: str):
        self.url = url
        self.position = 0
        with open_url(url) as response:
            self.size = int(response.headers["Content-Length"])
            self.version = response.headers["Last-Modified"]

    def readable(self) -> bool:
        return True

    def seekable(self) -> bool:
        return True

    def tell(self) -> int:
        return self.position

    def seek(self, offset: int, whence: int = io.SEEK_SET) -> int:
        self.position = offset + {io.SEEK_SET: 0, io.SEEK_CUR: self.position, io.SEEK_END: self.size}[whence]
        return self.position

    def readinto(self, buffer) -> int:
        end = min(self.position + len(buffer), self.size)
        if self.position >= end:
            return 0
        with open_url(self.url, {"Range": f"bytes={self.position}-{end - 1}"}) as response:
            if response.status != 206 or response.headers["Last-Modified"] != self.version:
                raise SystemExit("O arquivo remoto mudou durante a leitura. Tente de novo.")
            content = response.read()
        buffer[: len(content)] = content
        self.position += len(content)
        return len(content)


def fetch_archive(url: str, path: Path) -> None:
    with open_url(url) as response, path.open("wb") as target:
        shutil.copyfileobj(response, target, 1024 * 1024)
    with zipfile.ZipFile(path) as archive:
        if damaged := archive.testzip():
            raise SystemExit(f"Arquivo corrompido no pacote baixado: {damaged}")


def fetch_alternate_names(url: str, path: Path) -> None:
    with zipfile.ZipFile(CITIES) as archive, archive.open("cities5000.txt") as lines:
        cities = {line.split(b"\t", 1)[0] for line in lines}
    remote = io.BufferedReader(RemoteFile(url), BLOCK_BYTES)
    with (
        zipfile.ZipFile(remote) as archive,
        archive.open("alternateNamesV2.txt") as lines,
        gzip.open(path, "wb", 6) as target,
    ):
        for line in lines:
            _, feature, language, _ = line.split(b"\t", 3)
            if language in PORTUGUESE or (language == b"wkdt" and feature in cities):
                target.write(line)


def fetch_json(url: str, path: Path) -> None:
    with open_url(url) as response:
        content = response.read()
    json.loads(content)
    path.write_bytes(content)


def query_labels(url: str, identifiers: list[str]) -> list[dict]:
    values = " ".join(f"wd:{identifier}" for identifier in identifiers)
    query = f"""SELECT ?item ?label WHERE {{
  VALUES ?item {{ {values} }}
  ?item rdfs:label ?label.
  FILTER(LANG(?label) IN ("pt-br", "pt"))
}}"""
    request = urllib.request.Request(
        url,
        data=urllib.parse.urlencode({"query": query}).encode(),
        headers={"User-Agent": CLIENT, "Accept": "application/sparql-results+json"},
    )
    for attempt in range(1, ATTEMPTS + 1):
        try:
            with urllib.request.urlopen(request, timeout=90) as response:
                return json.load(response)["results"]["bindings"]
        except urllib.error.HTTPError as error:
            if error.code not in BUSY_STATUSES or attempt == ATTEMPTS:
                raise SystemExit(f"O Wikidata respondeu HTTP {error.code}. Tente mais tarde.")
            print(f"Wikidata ocupado (HTTP {error.code}), nova tentativa em instantes", flush=True)
            time.sleep(RETRY_SECONDS * attempt)


def fetch_labels(url: str, path: Path) -> None:
    identifiers = sorted(natural_earth.read_wikidata_identifiers())
    labels = {}
    for start in range(0, len(identifiers), WIKIDATA_BATCH):
        for row in query_labels(url, identifiers[start : start + WIKIDATA_BATCH]):
            identifier = row["item"]["value"].rsplit("/", 1)[1]
            labels.setdefault(identifier, {})[row["label"]["xml:lang"]] = row["label"]["value"]
    print(f"Wikidata: {len(labels)} de {len(identifiers)} itens com nome em português", flush=True)
    with gzip.open(path, "wt", encoding="utf-8") as target:
        json.dump(labels, target, ensure_ascii=False)


def download(url: str, path: Path, fetch: Callable[[str, Path], None]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(path.parent).free < MINIMUM_FREE_BYTES:
        raise SystemExit("Menos de 4 GB livres no disco. Nada foi baixado.")
    temporary = path.with_name(path.name + ".tmp")
    try:
        fetch(url, temporary)
        temporary.replace(path)
    finally:
        temporary.unlink(missing_ok=True)
    print(f"{path.name}: {path.stat().st_size / 1e6:.2f} MB baixados", flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa nomes de lugares do Natural Earth, GeoNames, CLDR e Wikidata.")
    parser.add_argument("--refresh", action="store_true", help="baixa de novo mesmo que o arquivo já exista")
    refresh = parser.parse_args().refresh
    jobs = [
        (f"{NATURAL_EARTH_URL}/{folder}/{layer}.zip", natural_earth_path(layer), fetch_archive)
        for layer, folder in NATURAL_EARTH_LAYERS.items()
    ]
    jobs += [
        (f"{GEONAMES_URL}/{CITIES.name}", CITIES, fetch_archive),
        (f"{GEONAMES_URL}/alternateNamesV2.zip", ALTERNATE_NAMES, fetch_alternate_names),
        (CLDR_TERRITORIES_URL, CLDR_TERRITORIES, fetch_json),
        (CLDR_ZONES_URL, CLDR_ZONES, fetch_json),
        (WIKIDATA_URL, WIKIDATA_LABELS, fetch_labels),
    ]
    for url, path, fetch in jobs:
        if path.exists() and not refresh:
            print(f"{path.name}: já baixado. Use --refresh para atualizar.")
        else:
            download(url, path, fetch)


if __name__ == "__main__":
    main()
