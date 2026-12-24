from pathlib import Path

DATA = Path(__file__).resolve().parents[2] / "data"
WORK = Path.home() / "earth-water-work"
TYPE_IDENTIFIER = WORK / "gebco_2026_tid_geotiff.zip"
CLASSIFIED = WORK / "gebco_classes.tif"
ELEVATION = DATA / "source/gebco_2026/gebco_2026_geotiff.zip"
COPERNICUS = DATA / "source/copernicus_glo30"
