# /// script
# requires-python = ">=3.11"
# dependencies = ["duckdb>=1.4"]
# ///
import argparse
import json

import duckdb

from scenes import REGIONS, tagged_path

OVERTURE_RELEASE = "2026-12-16.0"
CATALOG = f"https://stac.overturemaps.org/{OVERTURE_RELEASE}/collections.parquet"


def read_tagged(region: str) -> dict[str, dict]:
    west, south, east, north = REGIONS[region]
    area = f"bbox.xmin <= {east} AND bbox.xmax >= {west} AND bbox.ymin <= {north} AND bbox.ymax >= {south}"
    connection = duckdb.connect()
    connection.execute("INSTALL httpfs; LOAD httpfs; SET s3_region='us-west-2'; SET http_retries=6")
    connection.execute("SET memory_limit='800MB'; SET threads=2; SET enable_geoparquet_conversion=false")
    files = connection.execute(
        f"SELECT assets.aws.alternate.s3.href FROM read_parquet('{CATALOG}') WHERE collection = 'building' AND {area}"
    ).fetchall()
    rows = connection.execute(
        f"""SELECT id, facade_color, roof_color FROM read_parquet({[row[0] for row in files]})
        WHERE {area} AND (facade_color IS NOT NULL OR roof_color IS NOT NULL)"""
    ).fetchall()
    return {identifier: {"facade": facade, "roof": roof} for identifier, facade, roof in rows}


def main() -> None:
    parser = argparse.ArgumentParser(description="Baixa as cores de fachada e telhado informadas na Overture Maps.")
    parser.add_argument("--region", choices=REGIONS, required=True)
    region = parser.parse_args().region
    path = tagged_path(region)
    path.parent.mkdir(parents=True, exist_ok=True)
    colors = read_tagged(region)
    path.write_text(json.dumps({"release": OVERTURE_RELEASE, "buildings": colors}, indent=1) + "\n")
    print(f"{region}: {len(colors)} prédios com cor informada", flush=True)


if __name__ == "__main__":
    main()
