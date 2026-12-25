# /// script
# requires-python = ">=3.11"
# dependencies = ["h5py>=3", "numpy>=2"]
# ///
import http.client
import struct
import tempfile
import time
import urllib.request
import zlib
from pathlib import Path

import h5py
import numpy as np

from sources import ARCHIVE, CELLS_PER_DEGREE, COLUMNS, CONSTITUENTS, OCEAN_TIDES, ROWS, SOURCE

CHUNK = 1 << 20
ATTEMPTS = 60
TIMEOUT_SECONDS = 180
LOCAL_HEADER_SIGNATURE = b"PK\x03\x04"
LOCAL_HEADER = struct.Struct("<4s5H3I2H")
CENTRAL_ENTRY = struct.Struct("<4s6H3I5H2I")
DESCRIPTOR_FLAG = 8


def log(message: str) -> None:
    print(f"[{time.strftime('%H:%M:%S')}] {message}", flush=True)


def download_range(first: int, last: int):
    failures = 0
    while first <= last:
        try:
            request = urllib.request.Request(ARCHIVE, headers={"Range": f"bytes={first}-{last}"})
            with urllib.request.urlopen(request, timeout=TIMEOUT_SECONDS) as response:
                if response.status != 206:
                    raise SystemExit(f"O servidor não aceitou a leitura parcial: HTTP {response.status}")
                while chunk := response.read(CHUNK):
                    first += len(chunk)
                    failures = 0
                    yield chunk
        except (OSError, http.client.HTTPException) as error:
            log(f"Conexão perdida: {error}")
        if first <= last:
            failures += 1
            if failures == ATTEMPTS:
                raise SystemExit("Download interrompido. Rode de novo.")
            time.sleep(min(2 * failures, 30))


def fetch(first: int, last: int) -> bytes:
    return b"".join(download_range(first, last))


def locate(name: str) -> tuple[int, int]:
    with urllib.request.urlopen(urllib.request.Request(ARCHIVE, method="HEAD"), timeout=TIMEOUT_SECONDS) as response:
        length = int(response.headers["Content-Length"])
    tail = fetch(length - 65536, length - 1)
    position = tail.find(b"PK\x01\x02")
    while position >= 0:
        entry = CENTRAL_ENTRY.unpack_from(tail, position)
        start = position + CENTRAL_ENTRY.size
        if tail[start : start + entry[10]].decode() == name:
            header = LOCAL_HEADER.unpack(fetch(entry[16], entry[16] + LOCAL_HEADER.size - 1))
            first = entry[16] + LOCAL_HEADER.size + header[9] + header[10]
            return first, first + entry[8] - 1
        position = tail.find(b"PK\x01\x02", start)
    raise SystemExit(f"{name} não está no arquivo do EOT20")


class NestedArchive:
    def __init__(self, chunks):
        self.chunks = chunks
        self.inflater = zlib.decompressobj(-15)
        self.buffer = b""

    def fill(self) -> bool:
        for chunk in self.chunks:
            self.buffer += self.inflater.decompress(chunk)
            if self.buffer:
                return True
        return False

    def read(self, length: int) -> bytes:
        while len(self.buffer) < length:
            if not self.fill():
                raise SystemExit("O arquivo do EOT20 terminou antes do esperado")
        content, self.buffer = self.buffer[:length], self.buffer[length:]
        return content

    def entries(self):
        while (signature := self.read(4)) == LOCAL_HEADER_SIGNATURE:
            header = LOCAL_HEADER.unpack(signature + self.read(LOCAL_HEADER.size - 4))
            name = self.read(header[9]).decode()
            self.read(header[10])
            yield name, header

    def extract(self, header: tuple, target) -> None:
        if header[3] == 0:
            target.write(self.read(header[7]))
            return
        inflater = zlib.decompressobj(-15)
        checksum = 0
        while not inflater.eof:
            if not self.buffer and not self.fill():
                raise SystemExit("O arquivo do EOT20 terminou antes do esperado")
            content = inflater.decompress(self.buffer)
            self.buffer = inflater.unused_data
            checksum = zlib.crc32(content, checksum)
            target.write(content)
        expected = struct.unpack("<4s3I", self.read(16))[1] if header[2] & DESCRIPTOR_FLAG else header[6]
        if checksum != expected:
            raise SystemExit("Arquivo do EOT20 corrompido no download")


def reduce(path: Path) -> np.ndarray:
    with h5py.File(path) as contents:
        latitudes, longitudes = contents["lat"][:], contents["lon"][:]
        expected = -90 + np.arange(ROWS) / CELLS_PER_DEGREE, np.arange(COLUMNS + 1) / CELLS_PER_DEGREE
        if not (np.allclose(latitudes, expected[0]) and np.allclose(longitudes, expected[1])):
            raise SystemExit(f"Grade inesperada em {path.name}")
        parts = []
        for name in ("real", "imag"):
            variable = contents[name]
            values = variable[:, :COLUMNS].astype(np.float32)
            values[values == variable.attrs["_FillValue"]] = np.nan
            parts.append(values)
    return np.stack(parts)


def main() -> None:
    SOURCE.mkdir(parents=True, exist_ok=True)
    if all((SOURCE / f"{name}.npy").exists() for name in CONSTITUENTS):
        print(f"Download já completo: {SOURCE}")
        return
    archive = NestedArchive(download_range(*locate(OCEAN_TIDES)))
    with tempfile.TemporaryDirectory() as directory:
        for name, header in archive.entries():
            path = Path(directory) / "constituent.nc"
            with path.open("wb") as target:
                archive.extract(header, target)
            constituent = Path(name).name.removesuffix("_ocean_eot20.nc")
            if "__MACOSX" in name or constituent not in CONSTITUENTS:
                continue
            np.save(SOURCE / f"{constituent}.npy", reduce(path))
            log(f"{constituent} baixada")
    missing = [name for name in CONSTITUENTS if not (SOURCE / f"{name}.npy").exists()]
    if missing:
        raise SystemExit(f"Constantes ausentes no EOT20: {', '.join(missing)}")


if __name__ == "__main__":
    main()
