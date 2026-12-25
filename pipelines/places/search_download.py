# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import argparse
import gzip
import shutil
import urllib.request
from pathlib import Path

from search_sources import DOWNLOADS

CLIENT = "earth-places-pipeline/1.0"
MINIMUM_FREE_BYTES = 6 * 1024**3


def download(url: str, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(path.parent).free < MINIMUM_FREE_BYTES:
        raise SystemExit("Menos de 6 GB livres no disco. Nada foi baixado.")
    request = urllib.request.Request(url, headers={"User-Agent": CLIENT, "Accept-Encoding": "gzip"})
    temporary = path.with_name(path.name + ".tmp")
    try:
        with urllib.request.urlopen(request, timeout=300) as response, temporary.open("wb") as target:
            compressed = response.headers.get("Content-Encoding") == "gzip"
            shutil.copyfileobj(gzip.GzipFile(fileobj=response) if compressed else response, target)
        temporary.replace(path)
    finally:
        temporary.unlink(missing_ok=True)
    print(f"{path.name}: {path.stat().st_size / 1e6:.2f} MB baixados", flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa as fontes da busca de lugares: GeoNames e IBGE.")
    parser.add_argument("--refresh", action="store_true", help="baixa de novo mesmo que o arquivo já exista")
    refresh = parser.parse_args().refresh
    for path, url in DOWNLOADS.items():
        if path.exists() and not refresh:
            print(f"{path.name}: já baixado. Use --refresh para atualizar.")
        else:
            download(url, path)


if __name__ == "__main__":
    main()
