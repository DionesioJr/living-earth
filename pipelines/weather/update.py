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

import clouds
import sea_ice
from remote import SourceUnavailable, fetch, log

BUCKET = "https://noaa-gfs-bdp-pds.s3.amazonaws.com"
WIDTH, HEIGHT = 1440, 721
MISSING_VALUE = -32768
CYCLE_HOURS = 6
CYCLES_TO_TRY = 5
WORKERS = 2
KEPT_VERSIONS = 2
GLACIAL_ICE_SOIL_TYPE = 16
SOIL_TYPE_RECORD = "SOTYP:surface"
TIME_FORMAT = "%Y-%m-%dT%H:%M:%SZ"
METADATA = {
    "source": "NOAA/NCEP Global Forecast System (GFS), 0.25 degree",
    "attribution": "NOAA/NCEP Global Forecast System (GFS), NOAA Open Data Dissemination (NODD)",
}


class Field(NamedTuple):
    record: str
    unit: str
    scale: float
    offset: float = 0.0
    source_factor: float = 1.0
    source_offset: float = 0.0


FIELDS = {
    "temperature": Field("TMP:2 m above ground", "degC", 0.01, source_offset=-273.15),
    "wind_east": Field("UGRD:10 m above ground", "m/s", 0.01),
    "wind_north": Field("VGRD:10 m above ground", "m/s", 0.01),
    "cloud_cover": Field("TCDC:entire atmosphere", "%", 0.01),
    "precipitation_rate": Field("PRATE:surface", "mm/h", 0.01, source_factor=3600),
    "snow_depth": Field("SNOD:surface", "m", 0.001),
    "sea_ice_concentration": Field("ICEC:surface", "%", 0.01, source_factor=100),
    "land_ice": Field("LAND:surface", "1", 1.0),
    "pressure": Field("PRMSL:mean sea level", "hPa", 0.01, offset=1000.0, source_factor=0.01),
    "relative_humidity": Field("RH:2 m above ground", "%", 0.01),
}


def find_latest(now: datetime) -> tuple[datetime, int, dict[str, str]]:
    valid_time = (now + timedelta(minutes=30)).replace(minute=0, second=0, microsecond=0)
    newest = now.replace(hour=now.hour - now.hour % CYCLE_HOURS, minute=0, second=0, microsecond=0)
    for age in range(CYCLES_TO_TRY):
        cycle = newest - timedelta(hours=CYCLE_HOURS * age)
        forecast_hour = round((valid_time - cycle) / timedelta(hours=1))
        prefix = f"{BUCKET}/gfs.{cycle:%Y%m%d}/{cycle:%H}/atmos/gfs.t{cycle:%H}z"
        urls = [f"{prefix}.pgrb2.0p25.f{forecast_hour:03d}", f"{prefix}.sfluxgrbf{forecast_hour:03d}.grib2"]
        indexes = {url: fetch(f"{url}.idx") for url in urls}
        if None not in indexes.values():
            return cycle, forecast_hour, {url: index.decode() for url, index in indexes.items()}
    raise SourceUnavailable("Nenhum ciclo recente do GFS está disponível")


def locate_record(index: str, record: str, forecast_hour: int) -> tuple[int, int]:
    lines = [line.split(":") for line in index.splitlines()]
    step = f"{forecast_hour} hour fcst" if forecast_hour else "anl"
    matches = [i for i, line in enumerate(lines) if ":".join(line[3:5]) == record and line[5] == step]
    if len(matches) != 1:
        raise SystemExit(f"Campo {record} aparece {len(matches)} vezes no índice, esperada 1.")
    return int(lines[matches[0]][1]), int(lines[matches[0] + 1][1]) - 1


def decode(message: bytes, record: str, valid_time: datetime) -> tuple[np.ma.MaskedArray, rasterio.Affine]:
    with rasterio.Env(GRIB_NORMALIZE_UNITS="NO"), MemoryFile(message) as memory, memory.open() as dataset:
        tags = dataset.tags(1)
        if tags["GRIB_ELEMENT"] != record.split(":")[0]:
            raise SystemExit(f"Campo inesperado: {tags['GRIB_ELEMENT']}, esperado {record}")
        if int(tags["GRIB_VALID_TIME"].split()[0]) != int(valid_time.timestamp()):
            raise SystemExit(f"Horário de validade inesperado em {record}: {tags['GRIB_VALID_TIME']}")
        return dataset.read(1, masked=True).astype(np.float64), dataset.transform


def decode_field(message: bytes, field: Field, valid_time: datetime) -> np.ma.MaskedArray:
    values, grid = decode(message, field.record, valid_time)
    if values.shape != (HEIGHT, WIDTH) or not np.allclose(grid[:6], (0.25, 0, -180.125, 0, -0.25, 90.125)):
        raise SystemExit(f"Grade inesperada em {field.record}: {values.shape}, {grid[:6]}")
    return values * field.source_factor + field.source_offset


def mark_land_ice(land: np.ma.MaskedArray, message: bytes, valid_time: datetime) -> np.ma.MaskedArray:
    soil_type, grid = decode(message, SOIL_TYPE_RECORD, valid_time)
    rows = np.floor((90 - np.arange(HEIGHT) / 4 - grid.f) / grid.e).astype(int).clip(0, soil_type.shape[0] - 1)
    columns = np.floor((np.arange(WIDTH) / 4 - 180 - grid.c) / grid.a).astype(int) % soil_type.shape[1]
    return land * (soil_type[np.ix_(rows, columns)] == GLACIAL_ICE_SOIL_TYPE)


def encode(name: str, field: Field, values: np.ma.MaskedArray) -> bytes:
    stored = np.rint((values - field.offset) / field.scale)
    if stored.min() <= MISSING_VALUE or stored.max() > 32767:
        raise SystemExit(f"{name} não cabe em 16 bits: de {stored.min()} a {stored.max()}")
    return zlib.compress(stored.filled(MISSING_VALUE).astype("<i2").tobytes(), 6)


def remove_old_versions(output: Path, current: str) -> None:
    versions = sorted((path for path in output.iterdir() if path.is_dir()), key=lambda path: path.stat().st_mtime)
    others = [path for path in versions if path.name != current]
    for path in others[: len(others) - KEPT_VERSIONS + 1]:
        shutil.rmtree(path)


def update_clouds(output: Path) -> None:
    output.mkdir(parents=True, exist_ok=True)
    clouds.publish(output)


def update_current(output: Path) -> None:
    output.mkdir(parents=True, exist_ok=True)
    metadata_path = output / "metadata.json"

    now = datetime.now(timezone.utc)
    cycle, forecast_hour, indexes = find_latest(now)
    ice = sea_ice.load_latest(output, now.date())
    valid_time = cycle + timedelta(hours=forecast_hour)
    times = {"cycle": cycle.strftime(TIME_FORMAT), "valid_time": valid_time.strftime(TIME_FORMAT)}
    ice_time = f"{ice.day}T12:00:00Z"
    if metadata_path.exists():
        published = json.loads(metadata_path.read_text())
        published_ice_time = published["fields"]["sea_ice_concentration"].get("valid_time")
        if times.items() <= published.items() and published_ice_time == ice_time:
            print(f"Já está atualizado: ciclo {times['cycle']}, válido para {times['valid_time']}, gelo marinho de {ice.day}.")
            return

    log(f"Baixando o ciclo {times['cycle']}, previsão de {forecast_hour} h, válida para {times['valid_time']}")
    fields_url, native_url = indexes
    requests = {name: (fields_url, field.record) for name, field in FIELDS.items()} | {"soil_type": (native_url, SOIL_TYPE_RECORD)}
    with ThreadPoolExecutor(WORKERS) as pool:
        bodies = pool.map(lambda item: fetch(item[0], locate_record(indexes[item[0]], item[1], forecast_hour)), requests.values())
        messages = dict(zip(requests, bodies))
    if None in messages.values():
        raise SourceUnavailable("O arquivo do GFS sumiu durante o download")

    values = {name: decode_field(messages[name], field, valid_time) for name, field in FIELDS.items()}
    land = values["land_ice"]
    values["land_ice"] = mark_land_ice(land, messages["soil_type"], valid_time)
    observed = ice.origin <= sea_ice.COASTAL_ESTIMATE
    origin = np.where(~observed & (land == 1).filled(False), sea_ice.LAND, ice.origin).astype(np.uint8)
    values["sea_ice_concentration"] = np.ma.masked_array(
        np.where(observed, ice.concentration, values["sea_ice_concentration"].filled(0)), origin == sea_ice.LAND
    )
    contents = {name: encode(name, field, values[name]) for name, field in FIELDS.items()}
    contents["sea_ice_origin"] = zlib.compress(origin.tobytes(), 6)

    version = f"{cycle:%Y%m%dT%HZ}_f{forecast_hour:03d}_ice{ice.day:%Y%m%d}"
    directory = output / version
    if directory.exists():
        shutil.rmtree(directory)
    directory.mkdir()
    for name, content in contents.items():
        (directory / f"{name}.bin").write_bytes(content)

    metadata = METADATA | times | {
        "created_time": datetime.now(timezone.utc).strftime(TIME_FORMAT),
        "width": WIDTH,
        "height": HEIGHT,
        "encoding": "zlib-i16le",
        "missing_value": MISSING_VALUE,
        "fields": {
            name: {"file": f"{version}/{name}.bin", "unit": field.unit, "scale": field.scale, "offset": field.offset}
            for name, field in FIELDS.items()
        },
    }
    metadata["fields"]["sea_ice_concentration"] |= sea_ice.METADATA | {
        "valid_time": ice_time,
        "fallback": METADATA | {"valid_time": times["valid_time"]},
        "origin": {"file": f"{version}/sea_ice_origin.bin", "encoding": "zlib-u8", "values": sea_ice.ORIGINS},
    }
    temporary = metadata_path.with_name("metadata.json.tmp")
    temporary.write_text(json.dumps(metadata, indent=2) + "\n")
    temporary.replace(metadata_path)
    remove_old_versions(output, version)
    downloaded, published_size = (sum(map(len, group.values())) / 1e6 for group in (messages, contents))
    log(f"Publicado em {directory}: {downloaded:.1f} MB baixados, {published_size:.1f} MB gravados")


def main() -> None:
    parser = argparse.ArgumentParser(description="Atualiza de uma vez o tempo, a neve, o gelo e a previsão de nuvens com os ciclos mais recentes do GFS.")
    parser.add_argument("--output", type=Path, default=Path(__file__).resolve().parents[2] / "data/weather/current", help="pasta do tempo atual; as nuvens vão para a pasta clouds ao lado dela")
    options = parser.parse_args()
    parts = {
        "Nuvens": lambda: update_clouds(options.output.parent / "clouds"),
        "Tempo, neve e gelo": lambda: update_current(options.output),
    }
    failed = []
    for name, update in parts.items():
        try:
            update()
        except (SourceUnavailable, SystemExit, OSError) as error:
            log(f"{name} sem atualização: {error}. Os dados já publicados continuam intactos.")
            failed.append(name)
    if failed:
        raise SystemExit(f"Não atualizado: {', '.join(failed)}.")
    log("Tudo atualizado.")


if __name__ == "__main__":
    main()
