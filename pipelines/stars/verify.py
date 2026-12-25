# /// script
# requires-python = ">=3.11"
# dependencies = ["astropy>=7"]
# ///
import json
import math
import struct
import zlib

import astropy.units as u
from astropy.coordinates import AltAz, EarthLocation, SkyCoord
from astropy.time import Time
from astropy.utils import iers

from sources import FAINTEST_MAGNITUDE, OUTPUT, RECORD

iers.conf.auto_download = False
iers.conf.iers_degraded_accuracy = "warn"

RECIFE = EarthLocation(lat=-8.05 * u.deg, lon=-34.9 * u.deg)
STARS = {
    "Sirius": (101.287, -16.716, -1.44),
    "Mintaka": (83.002, -0.299, 2.25),
    "Alnilam": (84.053, -1.202, 1.69),
    "Alnitak": (85.190, -1.943, 1.74),
    "Acrux": (186.650, -63.099, 0.77),
    "Gacrux": (187.791, -57.113, 1.59),
}
TIMES = ("2026-12-25T01:00:00", "2026-05-15T00:00:00", "2045-05-15T00:00:00")
TOLERANCE_DEG = 0.02
TOLERANCE_MAGNITUDE = 0.6


def main() -> None:
    metadata = json.loads((OUTPUT / "metadata.json").read_text(encoding="utf-8"))
    raw = zlib.decompress((OUTPUT / metadata["file"]).read_bytes())
    stars = [
        (ra / 3.6e6, dec / 3.6e6, pm_ra, pm_dec, magnitude / 1000)
        for ra, dec, pm_ra, pm_dec, magnitude, _ in struct.iter_unpack(RECORD, raw)
    ]
    problems = []
    if len(stars) != metadata["count"] or not 8000 < len(stars) < 9500:
        problems.append(f"quantidade inesperada: {len(stars)}")
    if any(a[4] > b[4] for a, b in zip(stars, stars[1:])) or stars[-1][4] > FAINTEST_MAGNITUDE:
        problems.append("magnitudes fora de ordem ou do limite")
    for name, (ra, dec, magnitude) in STARS.items():
        near = [
            star
            for star in stars
            if math.hypot((star[0] - ra) * math.cos(math.radians(dec)), star[1] - dec) < TOLERANCE_DEG
        ]
        if not near or abs(near[0][4] - magnitude) > TOLERANCE_MAGNITUDE:
            problems.append(f"{name} não encontrada")
            continue
        star = near[0]
        coordinates = SkyCoord(
            star[0] * u.deg,
            star[1] * u.deg,
            pm_ra_cosdec=star[2] * u.mas / u.yr,
            pm_dec=star[3] * u.mas / u.yr,
            distance=100 * u.pc,
            obstime=Time("J2000"),
        )
        for text in TIMES:
            when = Time(text, scale="utc")
            moved = coordinates.apply_space_motion(new_obstime=when)
            seen = SkyCoord(moved.ra, moved.dec).transform_to(AltAz(obstime=when, location=RECIFE))
            print(f"{name} {text} altura {seen.alt.deg:.3f} azimute {seen.az.deg:.3f} magnitude {star[4]}")
    if problems:
        raise SystemExit("\n".join(problems))
    print(f"{len(stars)} estrelas conferidas")


if __name__ == "__main__":
    main()
