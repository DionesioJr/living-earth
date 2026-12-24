# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
import hashlib
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from regions import DATA, selected_region

BUCKET = "https://copernicus-dem-30m.s3.amazonaws.com"
OUTPUT = DATA / "source/copernicus_glo30"


def download(key: str, ocean: bool) -> str:
    path = OUTPUT / Path(key).name
    try:
        with urllib.request.urlopen(f"{BUCKET}/{key}", timeout=60) as response:
            checksum = response.headers["ETag"].strip('"')
            if path.exists() and hashlib.md5(path.read_bytes()).hexdigest() == checksum:
                return f"{path.name}: já estava íntegro"
            content = response.read()
    except urllib.error.HTTPError as error:
        if error.code == 404 and ocean:
            return f"{path.name}: não existe no acervo (célula só de oceano)"
        raise SystemExit(f"{path.name}: falha ao baixar ({error})")
    if hashlib.md5(content).hexdigest() != checksum:
        raise SystemExit(f"{path.name}: conteúdo não confere com o checksum")
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_bytes(content)
    temporary.replace(path)
    return f"{path.name}: {len(content) / 1e6:.1f} MB"


def main() -> None:
    region = selected_region()
    cells = [region.cell(row, column) for row in range(region.cell_rows) for column in range(region.cell_columns)]
    OUTPUT.mkdir(parents=True, exist_ok=True)
    prefix = "Copernicus_DSM_COG_10"
    files = [
        (f"{prefix}_{cell}_DEM/{name}", cell in region.ocean_cells)
        for cell in cells
        for name in (f"{prefix}_{cell}_DEM.tif", f"AUXFILES/{prefix}_{cell}_WBM.tif")
    ]
    with ThreadPoolExecutor(2) as pool:
        for message in pool.map(download, *zip(*files)):
            print(message, flush=True)


if __name__ == "__main__":
    main()
