import json
import tempfile
import zlib
from datetime import date, datetime, timedelta
from pathlib import Path
from typing import NamedTuple

import numpy as np
import rasterio
from rasterio.warp import transform

from remote import SourceUnavailable, fetch, log

ARCHIVE = "https://thredds.met.no/thredds/fileServer/osisaf/met.no/ice/amsr2_conc"
DAYS_TO_TRY = 8
OBSERVED, COASTAL_ESTIMATE, SATELLITE_GAP, UNOBSERVED_WATER, OUTSIDE_COVERAGE, LAND = range(6)
LAKE_MASK, LAND_MASK, NEAR_COAST = 32, 64, 128
METADATA = {
    "source": "EUMETSAT OSI SAF Global Sea Ice Concentration (AMSR3), OSI-408-g, daily mean of satellite observations",
    "attribution": "EUMETSAT OSI SAF, Global Sea Ice Concentration (AMSR3) (2026), OSI-408-g, doi: 10.15770/EUM_SAF_OSI_NRT_2023, CC BY 4.0",
}
ORIGINS = {
    OBSERVED: "OSI SAF satellite observation",
    COASTAL_ESTIMATE: "OSI SAF near-coast estimate, interpolated by the product from nearby observations",
    SATELLITE_GAP: "GFS fallback: OSI SAF missing value, mostly the gap around the North Pole",
    UNOBSERVED_WATER: "GFS fallback: water that OSI SAF masks as land or as a lake out of season",
    OUTSIDE_COVERAGE: "GFS fallback: outside the OSI SAF polar grids",
    LAND: "Land, no value",
}


class SeaIce(NamedTuple):
    day: date
    concentration: np.ndarray
    origin: np.ndarray


def sample(contents: dict[str, bytes], day: date) -> SeaIce:
    longitudes, latitudes = np.meshgrid(np.arange(1440) / 4 - 180, 90 - np.arange(721) / 4)
    concentration = np.zeros(latitudes.shape)
    origin = np.full(latitudes.shape, OUTSIDE_COVERAGE, np.uint8)
    with tempfile.TemporaryDirectory() as directory:
        for hemisphere, content in contents.items():
            path = Path(directory) / f"{hemisphere}.nc"
            path.write_bytes(content)
            with rasterio.open(f"netcdf:{path}:ice_conc") as dataset:
                tags = dataset.tags()
                if tags["NC_GLOBAL#start_date"][:10] != day.isoformat() or dataset.tags(1)["units"] != "%":
                    raise SystemExit(f"Conteúdo inesperado no OSI SAF {hemisphere} de {day}")
                percent = dataset.read(1, masked=True) * round(dataset.scales[0], 6)
                crs, grid, shape = dataset.crs, dataset.transform, dataset.shape
            with rasterio.open(f"netcdf:{path}:status_flag") as dataset:
                flags = dataset.read(1)
            nodes = np.nonzero(latitudes > 0 if hemisphere == "nh" else latitudes < 0)
            x, y = transform("EPSG:4326", crs, longitudes[nodes], latitudes[nodes])
            columns, rows = (np.floor(index).astype(int) for index in ~grid * (np.array(x), np.array(y)))
            inside = (rows >= 0) & (rows < shape[0]) & (columns >= 0) & (columns < shape[1])
            nodes = tuple(index[inside] for index in nodes)
            pixels = rows[inside], columns[inside]
            flag, values = flags[pixels], percent[pixels]
            origin[nodes] = np.select(
                [(flag & (LAND_MASK | LAKE_MASK)) > 0, np.ma.getmaskarray(values), (flag & NEAR_COAST) > 0],
                [UNOBSERVED_WATER, SATELLITE_GAP, COASTAL_ESTIMATE],
                OBSERVED,
            )
            concentration[nodes] = values.filled(0)
    return SeaIce(day, concentration, origin)


def load_published(root: Path) -> SeaIce | None:
    path = root / "metadata.json"
    if not path.exists():
        return None
    metadata = json.loads(path.read_text())
    entry = metadata.get("fields", {}).get("sea_ice_concentration", {})
    if entry.get("source") != METADATA["source"]:
        return None
    shape = metadata["height"], metadata["width"]
    stored = np.frombuffer(zlib.decompress((root / entry["file"]).read_bytes()), "<i2").reshape(shape)
    origin = np.frombuffer(zlib.decompress((root / entry["origin"]["file"]).read_bytes()), np.uint8).reshape(shape)
    return SeaIce(datetime.fromisoformat(entry["valid_time"]).date(), stored * entry["scale"] + entry["offset"], origin)


def load_latest(root: Path, today: date) -> SeaIce:
    published = load_published(root)
    try:
        for age in range(DAYS_TO_TRY):
            day = today - timedelta(days=age)
            if published and day <= published.day:
                break
            contents = {}
            for hemisphere in ("nh", "sh"):
                content = fetch(f"{ARCHIVE}/{day:%Y/%m}/ice_conc_{hemisphere}_polstere-100_amsr3_{day:%Y%m%d}1200.nc")
                if content is None:
                    break
                contents[hemisphere] = content
            else:
                log(f"Gelo marinho observado de {day} baixado do OSI SAF")
                return sample(contents, day)
    except SourceUnavailable as error:
        if published is None:
            raise
        log(f"ATENÇÃO: {error}. Mantido o último gelo marinho observado, de {published.day}.")
    if published is None:
        raise SourceUnavailable(f"O OSI SAF não tem gelo marinho dos últimos {DAYS_TO_TRY} dias")
    return published
