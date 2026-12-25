from pathlib import Path

DATA = Path(__file__).resolve().parents[2] / "data"
REGIONS = {
    "recife": (-35.4, -8.6, -34.7, -7.5),
    "fernando_de_noronha": (-32.70, -4.05, -32.15, -3.65),
}
OVERTURE_RELEASE = "2026-12-16.0"
CITY_SURVEYS = {
    "recife": (
        "https://dados.recife.pe.gov.br/dataset/1702c764-ec7a-4ef0-9861-8acd0e40c819/resource/"
        "b014a450-1e3d-4515-9d30-d5a21fe392b9/download/edificacoes-3d.zip"
    ),
}


def overture_path(region: str) -> Path:
    return DATA / f"source/buildings/{region}/overture.parquet"


def city_path(region: str) -> Path:
    return DATA / f"source/buildings/{region}/edificacoes-3d.zip"


def output_path(region: str) -> Path:
    return DATA / f"regions/{region}/buildings"
