import json
import urllib.parse
import urllib.request

import numpy as np

OVERPASS = "https://overpass-api.de/api/interpreter"
AGENT = "earth-water-color-pipeline/1.0"
QUERY_BOX = "-8.20,-34.93,-8.00,-34.82"
QUERY = f"""[out:json][timeout:120];
(way["natural"="reef"]({QUERY_BOX});way["man_made"="breakwater"]({QUERY_BOX}););
out geom;"""
REEF_BOUNDS = (-34.935, -8.200, -34.835, -8.030)
REEF_SIZE = (1024, 1736)
FARTHEST_M = 127.5
METRES_PER_DEGREE = 111_200.0
SWELL_BEARINGS = (67.5, 90.0, 112.5, 135.0)
FETCH_M = 3_000.0


def barriers(cache):
    if not cache.exists():
        body = urllib.parse.urlencode({"data": QUERY}).encode()
        request = urllib.request.Request(OVERPASS, body, {"User-Agent": AGENT})
        cache.write_bytes(urllib.request.urlopen(request, timeout=200).read())
    elements = json.loads(cache.read_text())["elements"]
    return [
        (
            element["tags"].get("natural", element["tags"].get("man_made")),
            [(node["lon"], node["lat"]) for node in element["geometry"]],
        )
        for element in elements
        if "geometry" in element
        and element.get("tags", {}).get("natural") != "coastline"
    ]


def distance_field(lines, bounds, size):
    west, south, east, north = bounds
    width, height = size
    step_x = (east - west) / width * METRES_PER_DEGREE * np.cos(np.radians((north + south) / 2))
    step_y = (north - south) / height * METRES_PER_DEGREE
    nearest = np.full((height, width), FARTHEST_M)
    for line in lines:
        points = [
            ((lon - west) / (east - west) * width, (north - lat) / (north - south) * height)
            for lon, lat in line
        ]
        for (ax, ay), (bx, by) in zip(points, points[1:]):
            left, right = sorted((ax, bx))
            top, bottom = sorted((ay, by))
            columns = np.arange(
                max(int(left - FARTHEST_M / step_x) - 1, 0),
                min(int(right + FARTHEST_M / step_x) + 2, width),
            )
            rows = np.arange(
                max(int(top - FARTHEST_M / step_y) - 1, 0),
                min(int(bottom + FARTHEST_M / step_y) + 2, height),
            )
            if not columns.size or not rows.size:
                continue
            x = (columns[None, :] + 0.5 - ax) * step_x
            y = (rows[:, None] + 0.5 - ay) * step_y
            dx, dy = (bx - ax) * step_x, (by - ay) * step_y
            along = np.clip((x * dx + y * dy) / max(dx * dx + dy * dy, 1e-9), 0.0, 1.0)
            found = np.hypot(x - along * dx, y - along * dy)
            window = np.ix_(rows, columns)
            nearest[window] = np.minimum(nearest[window], found)
    return np.round(nearest / FARTHEST_M * 255.0).astype(np.uint8)


def exposure(water, bounds, lines, side):
    west, south, east, north = bounds
    fine = water.shape[0]
    texel_m = (north - south) / fine * METRES_PER_DEGREE
    closed = ~water | (distance_field(lines, bounds, (fine, fine)) < texel_m / FARTHEST_M * 255.0)
    centres = ((np.arange(side) + 0.5) * fine / side).astype(int)
    rows, columns = np.meshgrid(centres, centres, indexing="ij")
    open_share = np.zeros((side, side))
    for bearing in SWELL_BEARINGS:
        step = np.radians(bearing)
        is_open = np.ones((side, side), bool)
        for reach in np.arange(1.0, FETCH_M / texel_m):
            row = np.clip((rows - np.cos(step) * reach).astype(int), 0, fine - 1)
            column = np.clip((columns + np.sin(step) * reach).astype(int), 0, fine - 1)
            is_open &= ~closed[row, column]
        open_share += is_open
    return open_share / len(SWELL_BEARINGS)
