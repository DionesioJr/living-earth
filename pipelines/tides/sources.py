from pathlib import Path

DATA = Path(__file__).resolve().parents[2] / "data"
SOURCE = DATA / "source/tides"
OUTPUT = DATA / "tides"

ARCHIVE = "https://www.seanoe.org/data/00683/79489/data/85762.zip"
OCEAN_TIDES = "ocean_tides.zip"
CONSTITUENTS = ("2N2", "J1", "K1", "K2", "M2", "M4", "MF", "MM", "N2", "O1", "P1", "Q1", "S2", "SSA", "T2")
EXCLUDED = {
    "S1": "driven by the daily cycle of the weather, with artefacts up to 45 m in river and polar cells of EOT20",
    "SA": "driven by the yearly cycle of the weather, absent beyond 66 degrees and with artefacts up to 13 m in EOT20",
}
PRODUCT_TIME = "2021-06-25T00:00:00Z"
ROWS, COLUMNS = 1441, 2880
CELLS_PER_DEGREE = 8
METADATA = {
    "source": "EOT20 global empirical ocean tide model from multi-mission satellite altimetry, ocean tides, 1/8 degree (DGFI-TUM, 2021)",
    "attribution": (
        "Hart-Davis M., Piccioni G., Dettmering D., Schwatke C., Passaro M., Seitz F. (2021). "
        "EOT20 - A global Empirical Ocean Tide model from multi-mission satellite altimetry. SEANOE. "
        "https://doi.org/10.17882/79489"
    ),
    "license": "CC BY 4.0, https://creativecommons.org/licenses/by/4.0/",
}
