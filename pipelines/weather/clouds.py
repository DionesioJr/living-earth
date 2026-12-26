# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4"]
# ///
import argparse
import json
import shutil
import zlib
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import NamedTuple

import numpy as np
import rasterio
from rasterio.io import MemoryFile

from remote import SourceUnavailable, fetch, log

BUCKET = "https://noaa-gfs-bdp-pds.s3.amazonaws.com"
OUTPUT = Path(__file__).resolve().parents[2] / "data/weather/clouds"
WIDTH, HEIGHT = 1440, 721
MISSING = 255
CYCLE_HOURS = 6
CYCLES_TO_TRY = 6
STEP_HOURS = 3
STEPS = 19
PAST_HOURS = 6
WORKERS = 4
KEPT_VERSIONS = 1
TIME_FORMAT = "%Y-%m-%dT%H:%M:%SZ"
COVER_QUANTUM = 4


class Field(NamedTuple):
    record: str
    factor: int
    scale: float
    offset: float = 0.0
    kind: str = "value"


def pressure(record: str, factor: int = 2) -> Field:
    return Field(record, factor, 100.0, kind="pressure")


FIELDS = {
    "low_cover": Field("LCDC:low cloud layer", 1, 1.0, kind="cover"),
    "middle_cover": Field("MCDC:middle cloud layer", 1, 1.0, kind="cover"),
    "high_cover": Field("HCDC:high cloud layer", 1, 1.0, kind="cover"),
    "convective_cover": Field("TCDC:convective cloud layer", 2, 1.0, kind="cover"),
    "cape": Field("CAPE:surface", 2, 25.0),
    "lifted_index": Field("LFTX:surface", 4, 0.25, -20.0),
    "rain_root": Field("PRATE:surface", 2, 1 / 32, kind="rain"),
    "ceiling": Field("HGT:cloud ceiling", 2, 100.0, kind="ceiling"),
    "low_base": pressure("PRES:low cloud bottom level"),
    "low_top": pressure("PRES:low cloud top level"),
    "convective_base": pressure("PRES:convective cloud bottom level"),
    "convective_top": pressure("PRES:convective cloud top level"),
    "middle_base": pressure("PRES:middle cloud bottom level"),
    "middle_top": pressure("PRES:middle cloud top level"),
    "high_base": pressure("PRES:high cloud bottom level"),
    "high_top": pressure("PRES:high cloud top level"),
    "wind_east_850": Field("UGRD:850 mb", 4, 1.0, -127.0),
    "wind_north_850": Field("VGRD:850 mb", 4, 1.0, -127.0),
    "wind_east_500": Field("UGRD:500 mb", 4, 1.0, -127.0),
    "wind_north_500": Field("VGRD:500 mb", 4, 1.0, -127.0),
    "wind_east_250": Field("UGRD:250 mb", 4, 1.0, -127.0),
    "wind_north_250": Field("VGRD:250 mb", 4, 1.0, -127.0),
    "height_850": Field("HGT:850 mb", 4, 100.0),
    "height_500": Field("HGT:500 mb", 4, 100.0),
    "height_250": Field("HGT:250 mb", 4, 100.0),
}


def grid_size(factor: int) -> tuple[int, int]:
    return WIDTH // factor, (HEIGHT - 1) // factor + 1


def index_url(cycle: datetime, hour: int) -> str:
    return f"{BUCKET}/gfs.{cycle:%Y%m%d}/{cycle:%H}/atmos/gfs.t{cycle:%H}z.pgrb2.0p25.f{hour:03d}"


def first_step(now: datetime) -> datetime:
    earliest = now - timedelta(hours=PAST_HOURS)
    return earliest.replace(hour=earliest.hour - earliest.hour % STEP_HOURS, minute=0, second=0, microsecond=0)


def find_cycle(now: datetime) -> tuple[datetime, int]:
    start = first_step(now)
    newest = now.replace(hour=now.hour - now.hour % CYCLE_HOURS, minute=0, second=0, microsecond=0)
    for age in range(CYCLES_TO_TRY):
        cycle = newest - timedelta(hours=CYCLE_HOURS * age)
        first_hour = max(int((start - cycle) / timedelta(hours=1)), STEP_HOURS)
        last_hour = first_hour + STEP_HOURS * (STEPS - 1)
        if fetch(f"{index_url(cycle, last_hour)}.idx") is not None:
            return cycle, first_hour
    raise SourceUnavailable("Nenhum ciclo recente do GFS está completo")


def locate(index: str, record: str, hour: int) -> tuple[int, int]:
    lines = [line.split(":") for line in index.splitlines()]
    found = [(i, line[5]) for i, line in enumerate(lines) if ":".join(line[3:5]) == record]
    instant = [i for i, step in found if step == f"{hour} hour fcst"]
    averaged = [i for i, step in found if step.endswith("ave fcst")]
    chosen = instant or averaged
    if len(chosen) != 1:
        raise SystemExit(f"Campo {record} não encontrado uma única vez na previsão de {hour} h.")
    return int(lines[chosen[0]][1]), int(lines[chosen[0] + 1][1]) - 1


def decode(message: bytes, record: str) -> np.ndarray:
    with rasterio.Env(GRIB_NORMALIZE_UNITS="NO"), MemoryFile(message) as memory, memory.open() as dataset:
        tags = dataset.tags(1)
        if tags["GRIB_ELEMENT"] != record.split(":")[0]:
            raise SystemExit(f"Campo inesperado: {tags['GRIB_ELEMENT']}, esperado {record}")
        grid = dataset.transform
        values = dataset.read(1, masked=True).astype(np.float64)
    if values.shape != (HEIGHT, WIDTH) or not np.allclose(grid[:6], (0.25, 0, -180.125, 0, -0.25, 90.125)):
        raise SystemExit(f"Grade inesperada em {record}: {values.shape}")
    return values.filled(np.nan)


def pressure_height(pascals: np.ndarray) -> np.ndarray:
    with np.errstate(invalid="ignore", divide="ignore"):
        pascals = np.where(pascals > 1000, pascals, np.nan)
        lower = 44330.8 * (1 - (pascals / 101325) ** 0.190263)
        upper = 11000 - 6341.6 * np.log(pascals / 22632)
    return np.where(pascals > 22632, lower, upper)


def fill_gaps(values: np.ndarray, rounds: int) -> np.ndarray:
    for _ in range(rounds):
        gaps = np.isnan(values)
        if not gaps.any():
            break
        neighbours = np.stack([np.roll(values, shift, axis) for axis in (0, 1) for shift in (-1, 1)])
        count = (~np.isnan(neighbours)).sum(axis=0)
        total = np.nansum(neighbours, axis=0)
        values = np.where(gaps & (count > 0), total / np.maximum(count, 1), values)
    return values


def reduce(values: np.ndarray, factor: int) -> np.ndarray:
    if factor == 1:
        return values
    reach = factor // 2
    offsets = [(row, column) for row in range(-reach, reach + 1) for column in range(-reach, reach + 1)]
    weights = [(1.0 if abs(row) < reach else 0.5) * (1.0 if abs(column) < reach else 0.5) for row, column in offsets]
    total = np.zeros_like(values)
    weight_sum = np.zeros_like(values)
    for (row, column), weight in zip(offsets, weights):
        shifted = np.roll(values, (row, column), (0, 1))
        known = ~np.isnan(shifted)
        total += np.where(known, shifted, 0) * weight
        weight_sum += known * weight
    with np.errstate(invalid="ignore"):
        average = np.where(weight_sum > 0, total / weight_sum, np.nan)
    return average[::factor, ::factor]


def encode(field: Field, values: np.ndarray) -> bytes:
    match field.kind:
        case "pressure":
            values = pressure_height(values)
        case "ceiling":
            values = np.where(values < 19000, values, np.nan)
        case "rain":
            values = np.sqrt(np.maximum(values, 0) * 3600)
        case "cover":
            values = np.rint(np.nan_to_num(values) / COVER_QUANTUM) * COVER_QUANTUM
    if field.kind in ("pressure", "ceiling"):
        values = fill_gaps(values, 3)
    values = reduce(values, field.factor)
    stored = np.clip(np.rint((values - field.offset) / field.scale), 0, MISSING - 1)
    if field.kind == "cover":
        stored = np.rint(stored / COVER_QUANTUM) * COVER_QUANTUM
    return np.where(np.isnan(values), MISSING, stored).astype(np.uint8).tobytes()


def download_step(cycle: datetime, hour: int, pool: ThreadPoolExecutor) -> tuple[bytes, int]:
    url = index_url(cycle, hour)
    index = fetch(f"{url}.idx")
    if index is None:
        raise SourceUnavailable(f"A previsão de {hour} h não está disponível")
    ranges = [locate(index.decode(), field.record, hour) for field in FIELDS.values()]
    messages = list(pool.map(lambda byte_range: fetch(url, byte_range), ranges))
    if None in messages:
        raise SourceUnavailable("O arquivo do GFS sumiu durante o download")
    contents = b"".join(encode(field, decode(message, field.record)) for field, message in zip(FIELDS.values(), messages))
    return zlib.compress(contents, 9), sum(map(len, messages))


def remove_old_versions(output: Path, current: str) -> None:
    others = sorted(
        (path for path in output.iterdir() if path.is_dir() and path.name != current),
        key=lambda path: path.stat().st_mtime,
    )
    for path in others[: max(len(others) - KEPT_VERSIONS, 0)]:
        shutil.rmtree(path)


def publish(output: Path, cycle: datetime | None = None, first_hour: int = STEP_HOURS) -> None:
    if cycle is None:
        cycle, first_hour = find_cycle(datetime.now(timezone.utc))
    version = f"{cycle:%Y%m%dT%HZ}_f{first_hour:03d}"
    directory = output / version
    metadata_path = output / "metadata.json"
    if metadata_path.exists() and json.loads(metadata_path.read_text()).get("version") == version:
        print(f"Nuvens já atualizadas: ciclo {cycle:{TIME_FORMAT}}.")
        return
    directory.mkdir(parents=True, exist_ok=True)
    steps, downloaded, written = [], 0, 0
    with ThreadPoolExecutor(WORKERS) as pool:
        for position in range(STEPS):
            hour = first_hour + STEP_HOURS * position
            path = directory / f"f{hour:03d}.bin"
            name, size = path.name, 0
            if not path.exists():
                content, size = download_step(cycle, hour, pool)
                partial = path.with_suffix(".tmp")
                partial.write_bytes(content)
                partial.replace(path)
            steps.append({"file": f"{version}/{name}", "valid_time": f"{cycle + timedelta(hours=hour):{TIME_FORMAT}}"})
            downloaded, written = downloaded + size, written + path.stat().st_size
            log(f"Nuvens: passo {position + 1} de {STEPS}, {steps[-1]['valid_time']}")
    metadata = {
        "source": "NOAA/NCEP Global Forecast System (GFS), 0.25 degree",
        "attribution": "NOAA/NCEP Global Forecast System (GFS), NOAA Open Data Dissemination (NODD)",
        "version": version,
        "cycle": f"{cycle:{TIME_FORMAT}}",
        "created_time": f"{datetime.now(timezone.utc):{TIME_FORMAT}}",
        "encoding": "zlib-u8",
        "missing_value": MISSING,
        "steps": steps,
        "fields": [
            {"name": name, "width": grid_size(field.factor)[0], "height": grid_size(field.factor)[1], "scale": field.scale, "offset": field.offset}
            for name, field in FIELDS.items()
        ],
    }
    temporary = metadata_path.with_name("metadata.json.tmp")
    temporary.write_text(json.dumps(metadata, indent=2) + "\n")
    temporary.replace(metadata_path)
    remove_old_versions(output, version)
    log(f"Nuvens publicadas em {directory}: {downloaded / 1e6:.0f} MB baixados, {written / 1e6:.1f} MB gravados")


def main() -> None:
    parser = argparse.ArgumentParser(description="Atualiza a previsão de nuvens do GFS para as próximas 48 horas.")
    parser.add_argument("--output", type=Path, default=OUTPUT)
    parser.add_argument("--cycle", help="ciclo do GFS, AAAAMMDDHH, para repetir uma data")
    parser.add_argument("--first-hour", type=int, default=STEP_HOURS, help="primeira hora de previsão do ciclo")
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    cycle = datetime.strptime(options.cycle, "%Y%m%d%H").replace(tzinfo=timezone.utc) if options.cycle else None
    publish(options.output, cycle, options.first_hour)


if __name__ == "__main__":
    try:
        main()
    except SourceUnavailable as error:
        raise SystemExit(f"{error}. Os dados já publicados continuam intactos.")
