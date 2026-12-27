import http.client
import threading
import time
from collections.abc import Iterator

from pmtiles.tile import deserialize_directory, deserialize_header, tileid_to_zxy, zxy_to_tileid

HOST = "build.protomaps.com"
BUILD = "20261226"
PATH = f"/{BUILD}.pmtiles"
CLIENT = "earth-rivers-pipeline/1.0"
ATTEMPTS = 6
RETRY_SECONDS = 5

Span = tuple[int, int]


class Archive:
    def __init__(self):
        self.local = threading.local()
        self.header = deserialize_header(self.read(0, 127))

    def read(self, offset: int, length: int) -> bytes:
        for attempt in range(1, ATTEMPTS + 1):
            try:
                connection = getattr(self.local, "connection", None)
                if connection is None:
                    connection = self.local.connection = http.client.HTTPSConnection(HOST, timeout=90)
                headers = {"Range": f"bytes={offset}-{offset + length - 1}", "User-Agent": CLIENT}
                connection.request("GET", PATH, headers=headers)
                response = connection.getresponse()
                content = response.read()
                if response.status == 206 and len(content) == length:
                    return content
                raise OSError(f"HTTP {response.status}")
            except (OSError, http.client.HTTPException) as error:
                self.local.connection = None
                if attempt == ATTEMPTS:
                    raise SystemExit(f"Falha ao ler {PATH}: {error}")
                time.sleep(RETRY_SECONDS * attempt)

    def tiles(self, zoom: int) -> dict[tuple[int, int], Span]:
        first, last = zxy_to_tileid(zoom, 0, 0), zxy_to_tileid(zoom + 1, 0, 0)
        found = {}
        for entry in self.entries(self.header["root_offset"], self.header["root_length"], first, last):
            span = (self.header["tile_data_offset"] + entry.offset, entry.length)
            for identifier in range(max(entry.tile_id, first), min(entry.tile_id + entry.run_length, last)):
                _, x, y = tileid_to_zxy(identifier)
                found[x, y] = span
        return found

    def entries(self, offset: int, length: int, first: int, last: int) -> Iterator:
        directory = deserialize_directory(self.read(offset, length))
        for index, entry in enumerate(directory):
            following = directory[index + 1].tile_id if index + 1 < len(directory) else last
            if entry.tile_id >= last:
                return
            if entry.run_length:
                yield entry
            elif following > first:
                leaf = self.header["leaf_directory_offset"] + entry.offset
                yield from self.entries(leaf, entry.length, first, last)
