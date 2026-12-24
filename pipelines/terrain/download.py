# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import http.client
import os
import time
import urllib.request
import zipfile
import zlib
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

URL = (
    "https://dap.ceda.ac.uk/bodc/gebco/global/gebco_2026/"
    "ice_surface_elevation/geotiff/gebco_2026_geotiff.zip?download=1"
)
EXPECTED_BYTES = 4_241_629_269
SEGMENT_BYTES = 16 * 1024 * 1024
SEGMENT_COUNT = -(-EXPECTED_BYTES // SEGMENT_BYTES)
ATTEMPTS = 10


def fetch_segment(index: int) -> bytes:
    first = index * SEGMENT_BYTES
    last = min(first + SEGMENT_BYTES, EXPECTED_BYTES) - 1
    request = urllib.request.Request(URL, headers={"Range": f"bytes={first}-{last}"})
    for attempt in range(1, ATTEMPTS + 1):
        try:
            with urllib.request.urlopen(request, timeout=60) as response:
                body = response.read()
                if response.status == 206 and len(body) == last - first + 1:
                    return body
                reason = f"HTTP {response.status}, {len(body)} bytes"
        except (OSError, http.client.HTTPException) as error:
            reason = str(error)
        print(f"Segmento {index}, tentativa {attempt} falhou: {reason}", flush=True)
        time.sleep(3 * attempt)
    raise SystemExit(f"Segmento {index} falhou. Rode de novo para retomar.")


def download(archive: Path, connections: int) -> None:
    partial = archive.with_suffix(".zip.part")
    journal = archive.with_suffix(".zip.segments")
    if not partial.exists():
        journal.unlink(missing_ok=True)
        partial.touch()
    finished = set(map(int, journal.read_text().split())) if journal.exists() else set()

    def store(index: int) -> int:
        os.pwrite(partial_file.fileno(), fetch_segment(index), index * SEGMENT_BYTES)
        return index

    with partial.open("r+b") as partial_file, journal.open("a") as journal_file:
        with ThreadPoolExecutor(connections) as pool:
            pending = [pool.submit(store, i) for i in range(SEGMENT_COUNT) if i not in finished]
            try:
                for count, future in enumerate(as_completed(pending), len(finished) + 1):
                    journal_file.write(f"{future.result()}\n")
                    journal_file.flush()
                    print(f"{count / SEGMENT_COUNT:.1%} baixado", flush=True)
            finally:
                pool.shutdown(cancel_futures=True)
    partial.rename(archive)
    journal.unlink()


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa o GEBCO_2026 com retomada.")
    parser.add_argument("--work-dir", type=Path, default=Path.home() / "earth-terrain-work")
    parser.add_argument("--connections", type=int, default=6)
    options = parser.parse_args()
    options.work_dir.mkdir(parents=True, exist_ok=True)
    archive = options.work_dir / "gebco_2026_geotiff.zip"

    if not archive.exists():
        download(archive, options.connections)

    print("Conferindo a integridade do zip.", flush=True)
    with zipfile.ZipFile(archive) as contents:
        names = contents.namelist()

    def is_intact(name: str) -> bool:
        with zipfile.ZipFile(archive) as contents, contents.open(name) as member:
            try:
                while member.read(8 * 1024 * 1024):
                    pass
            except (zipfile.BadZipFile, zlib.error):
                return False
        return True

    with ThreadPoolExecutor() as pool:
        broken = [name for name, intact in zip(names, pool.map(is_intact, names)) if not intact]
    if broken:
        raise SystemExit(f"Arquivos corrompidos dentro do zip: {', '.join(broken)}")
    print(f"Download concluído: {archive}", flush=True)


if __name__ == "__main__":
    main()
