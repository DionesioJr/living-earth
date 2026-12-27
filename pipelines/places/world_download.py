# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import codecs
import gzip
import shutil
import struct
import urllib.request
import zlib
from collections import Counter
from collections.abc import Iterator

from world_sources import ALL_COUNTRIES_URL, FEATURES, KINDS

CLIENT = "earth-places-pipeline/1.0"
BLOCK_BYTES = 1 << 20
MINIMUM_FREE_BYTES = 2 * 1024**3


def read_exactly(stream, size: int) -> bytes:
    content = b""
    while len(content) < size:
        part = stream.read(size - len(content))
        if not part:
            raise SystemExit("O download terminou antes do fim do arquivo.")
        content += part
    return content


def read_lines(url: str) -> Iterator[str]:
    request = urllib.request.Request(url, headers={"User-Agent": CLIENT})
    with urllib.request.urlopen(request, timeout=300) as response:
        header = read_exactly(response, 30)
        name_length, extra_length = struct.unpack("<HH", header[26:30])
        read_exactly(response, name_length + extra_length)
        inflater = zlib.decompressobj(-zlib.MAX_WBITS)
        decoder = codecs.getincrementaldecoder("utf-8")()
        rest = ""
        while not inflater.eof:
            block = response.read(BLOCK_BYTES)
            if not block:
                raise SystemExit("O download terminou antes do fim do arquivo.")
            *lines, rest = (rest + decoder.decode(inflater.decompress(block))).split("\n")
            yield from lines
        if rest:
            yield rest


def main() -> None:
    FEATURES.parent.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(FEATURES.parent).free < MINIMUM_FREE_BYTES:
        raise SystemExit("Menos de 2 GB livres no disco. Nada foi baixado.")
    counts = Counter()
    populated = Counter()
    temporary = FEATURES.with_name(FEATURES.name + ".tmp")
    with gzip.open(temporary, "wt", encoding="utf-8", compresslevel=6) as target:
        for line in read_lines(ALL_COUNTRIES_URL):
            row = line.split("\t")
            code = row[7]
            if code not in KINDS:
                continue
            counts[code] += 1
            population = int(row[14] or 0)
            populated[code] += population > 0
            elevation = row[15] or row[16]
            columns = (row[0], row[1], row[2], row[4], row[5], code, row[8], row[10], str(population), elevation)
            target.write("\t".join(columns) + "\n")
    temporary.replace(FEATURES)
    for code, total in counts.most_common():
        print(f"{code}: {total}, {populated[code]} com população")
    print(f"{FEATURES}: {FEATURES.stat().st_size / 1e6:.1f} MB")


if __name__ == "__main__":
    main()
