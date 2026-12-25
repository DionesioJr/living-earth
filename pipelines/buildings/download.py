# /// script
# requires-python = ">=3.11"
# dependencies = ["duckdb>=1.4"]
# ///
import argparse
import shutil
import urllib.request
import zipfile
from pathlib import Path

import duckdb

from regions import CITY_SURVEYS, OVERTURE_RELEASE, REGIONS, city_path, overture_path

CLIENT = "earth-buildings-pipeline/1.0"
CATALOG = f"https://stac.overturemaps.org/{OVERTURE_RELEASE}/collections.parquet"


def connect() -> duckdb.DuckDBPyConnection:
    connection = duckdb.connect()
    connection.execute("INSTALL httpfs; LOAD httpfs")
    connection.execute("SET memory_limit='800MB'; SET threads=2; SET s3_region='us-west-2'")
    connection.execute("SET preserve_insertion_order=false; SET enable_geoparquet_conversion=false")
    connection.execute("SET http_retries=6")
    return connection


def files_covering(connection: duckdb.DuckDBPyConnection, bounds: tuple[float, float, float, float]) -> list[str]:
    west, south, east, north = bounds
    rows = connection.execute(
        f"""SELECT assets.aws.alternate.s3.href FROM read_parquet('{CATALOG}')
        WHERE collection = 'building'
        AND bbox.xmin <= {east} AND bbox.xmax >= {west} AND bbox.ymin <= {north} AND bbox.ymax >= {south}"""
    ).fetchall()
    if not rows:
        raise SystemExit("Nenhum arquivo da Overture cobre a região.")
    return [row[0] for row in rows]


def download_overture(region: str) -> None:
    path = overture_path(region)
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + ".tmp")
    west, south, east, north = REGIONS[region]
    connection = connect()
    files = files_covering(connection, REGIONS[region])
    print(f"{region}: consultando {len(files)} arquivo(s) da Overture {OVERTURE_RELEASE}", flush=True)
    connection.execute(
        f"""COPY (
            SELECT id, geometry, subtype, class, names.primary AS name, height, num_floors, min_height,
                min_floor, sources, has_parts, is_underground
            FROM read_parquet({files})
            WHERE bbox.xmin <= {east} AND bbox.xmax >= {west} AND bbox.ymin <= {north} AND bbox.ymax >= {south}
        ) TO '{temporary.as_posix()}' (FORMAT parquet, COMPRESSION zstd)"""
    )
    temporary.replace(path)
    print(f"{region}: {path.stat().st_size / 1e6:.1f} MB gravados", flush=True)


def download_city(region: str) -> None:
    path = city_path(region)
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + ".tmp")
    request = urllib.request.Request(CITY_SURVEYS[region], headers={"User-Agent": CLIENT})
    with urllib.request.urlopen(request, timeout=330) as response, temporary.open("wb") as target:
        shutil.copyfileobj(response, target, 1024 * 1024)
    if not zipfile.is_zipfile(temporary):
        temporary.unlink()
        raise SystemExit("O arquivo da prefeitura veio incompleto.")
    temporary.replace(path)
    print(f"{region}: {path.stat().st_size / 1e6:.1f} MB da prefeitura baixados", flush=True)


def missing(path: Path, refresh: bool) -> bool:
    if path.exists() and not refresh:
        print(f"{path.name}: já baixado. Use --refresh para atualizar.")
        return False
    return True


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa as edificações da Overture Maps e da Prefeitura do Recife.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    parser.add_argument("--refresh", action="store_true", help="baixa de novo mesmo que o arquivo já exista")
    options = parser.parse_args()
    if options.region in CITY_SURVEYS and missing(city_path(options.region), options.refresh):
        download_city(options.region)
    if missing(overture_path(options.region), options.refresh):
        download_overture(options.region)


if __name__ == "__main__":
    main()
