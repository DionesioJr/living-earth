# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "rasterio>=1.4"]
# ///
import argparse
import json
import zlib
from datetime import datetime
from pathlib import Path

import numpy as np
from rasterio.io import MemoryFile
from rasterio.warp import transform

from remote import SourceUnavailable, fetch
from sea_ice import COASTAL_ESTIMATE, LAND, ORIGINS

DATA = Path(__file__).resolve().parents[2] / "data"
NSIDC = "https://noaadata.apps.nsidc.org/NOAA/G02135"
METAR = "https://aviationweather.gov/api/data/metar"
PLAUSIBLE = {
    "temperature": (-90, 60),
    "wind_east": (-90, 90),
    "wind_north": (-90, 90),
    "cloud_cover": (0, 100),
    "precipitation_rate": (0, 300),
    "snow_depth": (0, 30),
    "sea_ice_concentration": (0, 100),
    "land_ice": (0, 1),
    "pressure": (870, 1085),
    "relative_humidity": (0, 100),
}
PLACES = {
    "Recife": (-8.05, -34.9),
    "Fernando de Noronha": (-3.85, -32.42),
    "São Paulo": (-23.55, -46.63),
    "Londres": (51.51, -0.13),
    "Yakutsk": (62.03, 129.73),
    "Polo Sul": (-90, 0),
    "Ártico central": (88, 0),
}
LAND_ICE_PLACES = {
    "Groenlândia": (72, -40, 1),
    "Antártida": (-80, 0, 1),
    "Plataforma de Ross": (-80, -175, 1),
    "Islândia, Vatnajökull": (64.4, -16.8, 1),
    "Sibéria": (65, 110, 0),
    "Amazônia": (-5, -60, 0),
    "Ártico central": (88, 0, 0),
}
STATIONS = ("SBRF", "SBFN", "SBGR", "EGLL", "UEEE", "KJFK", "RJTT", "YSSY", "BIRK")
KNOT = 0.514444
RELIEF_LEVEL = 2
EXTENT_THRESHOLD = 15
EARTH_RADIUS_KM = 6371.0


def load_fields(root: Path, metadata: dict) -> dict[str, np.ma.MaskedArray]:
    fields = {}
    for name, entry in metadata["fields"].items():
        stored = np.frombuffer(zlib.decompress((root / entry["file"]).read_bytes()), "<i2")
        stored = stored.reshape(metadata["height"], metadata["width"])
        fields[name] = np.ma.masked_equal(stored, metadata["missing_value"]) * entry["scale"] + entry["offset"]
    return fields


def cell(latitude: float, longitude: float) -> tuple[int, int]:
    return round((90 - latitude) * 4), round((longitude + 180) * 4) % 1440


def check_ranges(fields: dict[str, np.ma.MaskedArray]) -> bool:
    passed = set(fields) == set(PLAUSIBLE)
    for name, (lowest, highest) in PLAUSIBLE.items():
        values = fields[name]
        plausible = lowest <= values.min() and values.max() <= highest
        passed &= plausible
        print(
            f"{'ok   ' if plausible else 'FALHA'} {name}: {values.min():.2f} a {values.max():.2f}, "
            f"média {values.mean():.2f}, sem dado {np.ma.count_masked(values) / values.size:.1%}"
        )
    return passed


def check_alignment(land: np.ndarray, relief_root: Path) -> bool:
    tiles = [
        [
            np.frombuffer(zlib.decompress((relief_root / f"{RELIEF_LEVEL}/{x}/{y}.bin").read_bytes()), "<i2").reshape(257, 257)[:-1, :-1]
            for x in range(2 ** (RELIEF_LEVEL + 1))
        ]
        for y in range(2**RELIEF_LEVEL)
    ]
    relief = np.block(tiles)
    rows = np.rint(np.arange(1, 720) / 720 * relief.shape[0]).astype(int)
    columns = np.rint(np.arange(1440) / 1440 * relief.shape[1]).astype(int) % relief.shape[1]
    reference = relief[np.ix_(rows, columns)] > 0
    weights = np.cos(np.radians(90 - np.arange(1, 720) / 4))
    agreement = {
        shift: float(np.average((np.roll(land[1:-1], shift, axis=1) == reference).mean(axis=1), weights=weights))
        for shift in (-720, -4, -2, -1, 0, 1, 2, 4)
    }
    best = max(agreement, key=agreement.get)
    listing = ", ".join(f"{shift / 4:+g}°: {value:.2%}" for shift, value in agreement.items())
    print(f"{'ok   ' if best == 0 else 'FALHA'} terra e mar iguais ao GEBCO por deslocamento de longitude: {listing}")
    return best == 0


def check_land_ice(land_ice: np.ma.MaskedArray, areas: np.ndarray) -> bool:
    wrong = [name for name, (latitude, longitude, expected) in LAND_ICE_PLACES.items() if land_ice[cell(latitude, longitude)] != expected]
    south = (land_ice[600:] * areas[600:]).sum() / 1e6
    total = (land_ice * areas).sum() / 1e6
    print(f"{'FALHA ' + ', '.join(wrong) if wrong else 'ok   '} gelo terrestre: Antártida {south:.2f}, planeta {total:.2f} milhões de km²")
    return not wrong


def check_sea_ice_origin(ice: np.ma.MaskedArray, origin: np.ndarray, areas: np.ndarray) -> bool:
    consistent = bool((np.ma.getmaskarray(ice) == (origin == LAND)).all())
    print(f"{'ok   ' if consistent else 'FALHA'} gelo marinho sem valor só em terra. Origem de cada célula:")
    for code, meaning in ORIGINS.items():
        selected = origin == code
        icy = selected & (ice.filled(0) >= EXTENT_THRESHOLD)
        print(f"      {code} {meaning}: {selected.sum()} células, {areas[icy].sum() / 1e6:.2f} milhões de km² com gelo")
    return consistent


def show_places(fields: dict[str, np.ma.MaskedArray]) -> None:
    for name, position in PLACES.items():
        at = {field: values[cell(*position)] for field, values in fields.items()}
        snow = "sem dado (mar aberto)" if at["snow_depth"] is np.ma.masked else f"{at['snow_depth']:.2f} m"
        ice = "sem valor (terra)" if at["sea_ice_concentration"] is np.ma.masked else f"{at['sea_ice_concentration']:.0f}%"
        print(
            f"{name}: {at['temperature']:.1f} °C, vento {np.hypot(at['wind_east'], at['wind_north']):.1f} m/s, "
            f"nuvens {at['cloud_cover']:.0f}%, chuva {at['precipitation_rate']:.2f} mm/h, umidade {at['relative_humidity']:.0f}%, "
            f"pressão {at['pressure']:.1f} hPa, neve {snow}, gelo marinho {ice}, "
            f"gelo terrestre {at['land_ice']:.0f}"
        )


def compare_stations(fields: dict[str, np.ma.MaskedArray], valid_time: datetime) -> None:
    try:
        body = fetch(f"{METAR}?ids={','.join(STATIONS)}&format=json&hours=3")
    except SourceUnavailable:
        body = None
    if not body:
        print("Estações METAR: serviço indisponível, comparação não feita.")
        return
    nearest = {}
    for report in json.loads(body):
        gap = abs(report["obsTime"] - valid_time.timestamp())
        if report.get("temp") is not None and gap < nearest.get(report["icaoId"], (np.inf,))[0]:
            nearest[report["icaoId"]] = gap, report
    differences = []
    for station, (gap, report) in nearest.items():
        at = {field: values[cell(report["lat"], report["lon"])] for field, values in fields.items()}
        wind = np.hypot(at["wind_east"], at["wind_north"])
        observed_wind = (report.get("wspd") or 0) * KNOT
        differences.append(at["temperature"] - report["temp"])
        print(
            f"{station} ({gap / 60:.0f} min de distância): temperatura {at['temperature']:.1f} contra {report['temp']} °C "
            f"({differences[-1]:+.1f}), vento {wind:.1f} contra {observed_wind:.1f} m/s ({wind - observed_wind:+.1f}), "
            f"pressão {at['pressure']:.1f} contra {report['altim']} hPa ({at['pressure'] - report['altim']:+.1f}), "
            f"nuvens {at['cloud_cover']:.0f}%, {report['rawOb'].split(' RMK')[0]}"
        )
    print(f"Temperatura em {len(differences)} estações: erro absoluto médio {np.abs(differences).mean():.1f} °C, viés {np.mean(differences):+.1f} °C")


def compare_sea_ice(ice: np.ma.MaskedArray, origin: np.ndarray, areas: np.ndarray, ice_time: datetime) -> None:
    latitudes = 90 - np.arange(721) / 4
    longitudes = -180 + np.arange(1440) / 4
    for name, letter, selected in (("north", "N", latitudes > 30), ("south", "S", latitudes < -39)):
        try:
            body = fetch(f"{NSIDC}/{name}/daily/geotiff/{ice_time:%Y/%m_%b}/{letter}_{ice_time:%Y%m%d}_concentration_v4.0.tif")
        except SourceUnavailable:
            body = None
        if not body:
            print(f"Gelo marinho {letter}: NSIDC indisponível, comparação não feita.")
            continue
        grid_longitudes, grid_latitudes = np.meshgrid(longitudes, latitudes[selected])
        with MemoryFile(body) as memory, memory.open() as dataset:
            x, y = transform("EPSG:4326", dataset.crs, grid_longitudes.ravel(), grid_latitudes.ravel())
            columns, rows = ~dataset.transform * (np.array(x), np.array(y))
            rows, columns = np.floor(rows).astype(int), np.floor(columns).astype(int)
            inside = (rows >= 0) & (rows < dataset.height) & (columns >= 0) & (columns < dataset.width)
            observed = np.full(rows.shape, 9999)
            observed[inside] = dataset.read(1)[rows[inside], columns[inside]]
        usable = (observed <= 1000) & (origin[selected].ravel() != LAND)
        observed = observed[usable] / 10
        published = ice.filled(0)[selected].ravel()[usable]
        satellite = origin[selected].ravel()[usable] <= COASTAL_ESTIMATE
        weights = areas[selected].ravel()[usable] / 1e6
        published_ice, observed_ice = published >= EXTENT_THRESHOLD, observed >= EXTENT_THRESHOLD
        either = published_ice | observed_ice
        print(
            f"Gelo marinho {'norte' if letter == 'N' else 'sul'}, mesmo dia da NSIDC ({ice_time:%Y-%m-%d}): "
            f"extensão publicada {weights[published_ice].sum():.2f} "
            f"(só satélite {weights[published_ice & satellite].sum():.2f}), NSIDC {weights[observed_ice].sum():.2f} milhões de km²; "
            f"só no publicado {weights[published_ice & ~observed_ice].sum():.2f}, só na NSIDC {weights[observed_ice & ~published_ice].sum():.2f}; "
            f"concentração publicada menos NSIDC onde há gelo: média {np.average((published - observed)[either], weights=weights[either]):+.1f}, "
            f"absoluta {np.average(np.abs(published - observed)[either], weights=weights[either]):.1f} pontos"
        )


def main() -> None:
    parser = argparse.ArgumentParser(description="Verifica o tempo, a neve e o gelo publicados.")
    parser.add_argument("--root", type=Path, default=DATA / "weather/current")
    options = parser.parse_args()
    metadata = json.loads((options.root / "metadata.json").read_text())
    valid_time = datetime.fromisoformat(metadata["valid_time"])
    fields = load_fields(options.root, metadata)
    ice, ice_entry = fields["sea_ice_concentration"], metadata["fields"]["sea_ice_concentration"]
    print(f"Ciclo {metadata['cycle']}, válido para {metadata['valid_time']}, gelo marinho de {ice_entry['valid_time']}")

    origin = np.frombuffer(zlib.decompress((options.root / ice_entry["origin"]["file"]).read_bytes()), np.uint8).reshape(ice.shape)
    edges = np.radians(np.clip(90.125 - np.arange(722) / 4, -90, 90))
    band = EARTH_RADIUS_KM**2 * np.radians(0.25) * -np.diff(np.sin(edges))
    areas = np.broadcast_to(band[:, None], (721, 1440))

    results = [
        check_ranges(fields),
        check_alignment(origin == LAND, DATA / "terrain"),
        check_land_ice(fields["land_ice"], areas),
        check_sea_ice_origin(ice, origin, areas),
    ]
    show_places(fields)
    compare_stations(fields, valid_time)
    compare_sea_ice(ice, origin, areas, datetime.fromisoformat(ice_entry["valid_time"]))
    if not all(results):
        raise SystemExit("Verificação com falhas.")
    print("Verificação concluída sem falhas.")


if __name__ == "__main__":
    main()
