import json
import math
import os
import time
import urllib.error
import urllib.parse
import urllib.request

os.environ.setdefault("GDAL_DISABLE_READDIR_ON_OPEN", "EMPTY_DIR")
os.environ.setdefault("GDAL_HTTP_MAX_RETRY", "5")
os.environ.setdefault("GDAL_HTTP_RETRY_DELAY", "2")

ATTEMPTS = 5
RETRY_SECONDS = 30
BUSY_STATUSES = (429, 502, 503, 504)
CLIENT = "earth-vegetation-pipeline/1.0"
CANOPY_URL = "https://dataforgood-fb-data.s3.amazonaws.com/forests/v2/global/dinov3_global_chm_v2_ml3"
CANOPY_LEVEL = 10
CANOPY_NODATA = 255
LAND_COVER_URL = (
    "https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/ESA_WorldCover_10m_2021_v200_{tile}_Map.tif"
)
COARSE_CANOPY_URL = (
    "https://libdrive.ethz.ch/public.php/dav/files/cO8or7iOe5dT2Rt/3deg_cogs/"
    "ETH_GlobalCanopyHeight_10m_2020_{tile}_Map.tif"
)
OVERPASS_URL = os.environ.get("EARTH_OVERPASS", "https://overpass-api.de/api/interpreter")
SENTINEL_CATALOG = "https://earth-search.aws.element84.com/v1/search"
SENTINEL_BAD_CLASSES = (0, 1, 3, 8, 9, 10)

COVER_TREE, COVER_GRASS, COVER_WATER, COVER_MANGROVE = 10, 30, 80, 95
COVER_CROPLAND = 40


def fetch(url: str, body: bytes | None = None, content_type: str = "application/json") -> bytes:
    headers = {"User-Agent": CLIENT, "Content-Type": content_type}
    with urllib.request.urlopen(urllib.request.Request(url, body, headers), timeout=180) as response:
        return response.read()


def overpass(query: str) -> dict:
    form = urllib.parse.urlencode({"data": query}).encode()
    for attempt in range(1, ATTEMPTS + 1):
        try:
            answer = json.loads(fetch(OVERPASS_URL, form, "application/x-www-form-urlencoded"))
        except (urllib.error.HTTPError, TimeoutError) as problem:
            if getattr(problem, "code", 504) not in BUSY_STATUSES or attempt == ATTEMPTS:
                raise
            print(f"Overpass ocupado ({problem}), nova tentativa em {RETRY_SECONDS} s", flush=True)
            headers = getattr(problem, "headers", None)
            time.sleep(max(int(headers and headers.get("Retry-After") or 0), RETRY_SECONDS))
            continue
        if "remark" in answer:
            raise SystemExit(f"Resposta incompleta do Overpass: {answer['remark']}")
        return answer
    raise SystemExit("Overpass sem resposta.")


def map_tiles(bounds: tuple[float, float, float, float]) -> list[str]:
    west, south, east, north = bounds

    def starts(low: float, high: float) -> range:
        return range(math.floor(low / 3) * 3, math.ceil(high / 3) * 3, 3)

    return [
        f"{'S' if latitude < 0 else 'N'}{abs(latitude):02}{'W' if longitude < 0 else 'E'}{abs(longitude):03}"
        for latitude in starts(south, north)
        for longitude in starts(west, east)
    ]


def quadkeys(bounds: tuple[float, float, float, float]) -> list[str]:
    west, south, east, north = bounds
    size = 2**CANOPY_LEVEL

    def column(longitude: float) -> int:
        return int((longitude + 180) / 360 * size)

    def row(latitude: float) -> int:
        return int((1 - math.asinh(math.tan(math.radians(latitude))) / math.pi) / 2 * size)

    def key(x: int, y: int) -> str:
        return "".join(str((x >> bit & 1) + 2 * (y >> bit & 1)) for bit in reversed(range(CANOPY_LEVEL)))

    return [key(x, y) for x in range(column(west), column(east) + 1) for y in range(row(north), row(south) + 1)]


def dry_season_scenes(longitude: float, latitude: float) -> list[dict]:
    query = {
        "collections": ["sentinel-2-l2a"],
        "intersects": {"type": "Point", "coordinates": [longitude, latitude]},
        "datetime": "2025-08-01T00:00:00Z/2026-12-20T00:00:00Z",
        "query": {"eo:cloud_cover": {"lt": 6}},
        "limit": 100,
    }
    features = json.loads(fetch(SENTINEL_CATALOG, json.dumps(query).encode()))["features"]
    dry = [item for item in features if int(item["properties"]["datetime"][5:7]) >= 8]
    return sorted(dry, key=lambda item: item["properties"]["eo:cloud_cover"])
