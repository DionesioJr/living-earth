# /// script
# requires-python = ">=3.11"
# dependencies = ["pmtiles==3.5.0", "mapbox-vector-tile==2.2.0", "shapely==2.2.0", "pyshp==3.2.0"]
# ///
import argparse
import shutil
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor

from build import collect_tiles, publish_tiles
from datasets import OUTPUT_ROOT, WORLD_BOUNDS
from protomaps import read_features
from protomaps_remote import BUILD, Archive
from tiling import Grid

ZOOM = 10
LEVEL = 7
STRIP = 32
COLUMNS_PER_TILE = 2 ** (ZOOM - LEVEL - 1)
DECIMALS = 4
SIMPLIFICATION_DEGREES = 0.0002
SMALLEST_AREA_DEGREES = 2e-6
WORKERS = 8
COMPRESSION = 6
BLOCK_BYTES = 8 * 1024 * 1024
GAP_BYTES = 96 * 1024
MINIMUM_FREE_BYTES = 2 * 1024**3
DOWNLOADS_AT_ONCE = 8


def convert(job: tuple[int, int, bytes]):
    x, y, content = job
    lines, areas = read_features(content, ZOOM, x, y)
    rivers = [
        (record, [list(part.simplify(SIMPLIFICATION_DEGREES).coords) for part in parts]) for record, parts in lines
    ]
    large = [(record, geometry) for record, geometry in areas if geometry.area >= SMALLEST_AREA_DEGREES]
    simplified = [(record, geometry.simplify(SIMPLIFICATION_DEGREES)) for record, geometry in large]
    return dict(collect_tiles(rivers, simplified, Grid(LEVEL, DECIMALS, WORLD_BOUNDS)))


def blocks(spans: list[tuple[int, int]]) -> list[list[tuple[int, int]]]:
    grouped = []
    for offset, length in spans:
        if grouped:
            start = grouped[-1][0][0]
            end = sum(grouped[-1][-1])
            if offset - end <= GAP_BYTES and offset + length - start <= BLOCK_BYTES:
                grouped[-1].append((offset, length))
                continue
        grouped.append([(offset, length)])
    return grouped


def read_block(archive: Archive, block: list[tuple[int, int]]) -> dict:
    start = block[0][0]
    content = archive.read(start, sum(block[-1]) - start)
    return {(offset, length): content[offset - start : offset - start + length] for offset, length in block}


def build_strip(archive: Archive, index: dict, first: int, pool: ProcessPoolExecutor, output) -> int:
    wanted = sorted((span, x, y) for (x, y), span in index.items() if first <= x < first + STRIP)
    spans = sorted({span for span, _, _ in wanted})
    contents = {}
    with ThreadPoolExecutor(DOWNLOADS_AT_ONCE) as downloads:
        for found in downloads.map(lambda block: read_block(archive, block), blocks(spans)):
            contents |= found
    jobs = [(x, y, contents[span]) for span, x, y in wanted]
    columns = range(first // COLUMNS_PER_TILE, (first + STRIP) // COLUMNS_PER_TILE)
    tiles = {}
    for found in pool.map(convert, jobs, chunksize=16):
        for tile, content in found.items():
            if tile[0] in columns:
                kept = tiles.setdefault(tile, {"rivers": [], "areas": []})
                kept["rivers"] += content["rivers"]
                kept["areas"] += content["areas"]
    for x in columns:
        for path in (output / str(x)).glob("*.bin"):
            path.unlink()
    return publish_tiles(tiles, output, remove_others=False, compression=COMPRESSION)


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera rios e lagos do mundo a partir do OpenStreetMap (Protomaps).")
    parser.add_argument("--columns", type=int, nargs=2, default=(0, 2**ZOOM), metavar=("DE", "ATE"))
    options = parser.parse_args()
    output = OUTPUT_ROOT / "rivers" / str(LEVEL)
    progress = OUTPUT_ROOT / "source/rivers/protomaps" / BUILD
    progress.mkdir(parents=True, exist_ok=True)
    output.mkdir(parents=True, exist_ok=True)
    archive = Archive()
    index = archive.tiles(ZOOM)
    print(f"{len(index)} blocos no zoom {ZOOM}", flush=True)
    with ProcessPoolExecutor(WORKERS) as pool:
        for first in range(*options.columns, STRIP):
            marker = progress / f"{first}.done"
            if marker.exists():
                continue
            if shutil.disk_usage(output).free < MINIMUM_FREE_BYTES:
                raise SystemExit("Menos de 2 GB livres no disco. Parando.")
            size = build_strip(archive, index, first, pool, output)
            marker.write_text(str(size))
            print(f"colunas {first} a {first + STRIP - 1}: {size / 1e6:.1f} MB", flush=True)


if __name__ == "__main__":
    main()
