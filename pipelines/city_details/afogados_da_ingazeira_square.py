# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2"]
# ///
import argparse
import math
from pathlib import Path

from shapely.geometry import Point

from pajeu_square import Frame, benches, edit_vegetation, open_front, outlines, publish

CATHEDRAL = -37.638129, -7.750058
HEADING = 243.4
SQUARE_WAY = 677256941
CLIPPED_REACH_M = 130.0
CLIPPED_HEIGHT_M = 4
NOTE = ("bancos da Praça Monsenhor Arruda Câmara e piso avermelhado diante da catedral: posição e tamanho estimados "
        "por foto de Pádua.gbr (CC0, 2024, Wikimedia Commons)")


def apron(frame: Frame) -> dict:
    sine, cosine = math.sin(math.radians(HEADING)), math.cos(math.radians(HEADING))
    corners = [(24.5, -9), (38, -9), (38, 9), (24.5, 9), (24.5, -9)]
    ring = [frame.degrees((u * sine + v * cosine, u * cosine - v * sine)) for u, v in corners]
    return {"kind": "walk_pavers", "order": 1, "rings": [ring]}


def main() -> None:
    parser = argparse.ArgumentParser(description="Acrescenta à praça da catedral o que a foto mostra.")
    parser.add_argument("--data", type=Path, required=True)
    data = parser.parse_args().data
    frame = Frame(*CATHEDRAL)
    source = data / "source/city_details/afogados_da_ingazeira/osm_squares.json"
    church = Point(0, 0).buffer(30)
    publish(data / "regions/afogados_da_ingazeira/city_details",
            benches(frame, outlines(source, SQUARE_WAY), church), [apron(frame)], NOTE)
    edit_vegetation(data / "regions/afogados_da_ingazeira/vegetation", *CATHEDRAL, CLIPPED_REACH_M,
                    open_front(HEADING, 20.0, 75.0, 11.0, CLIPPED_HEIGHT_M),
                    "vegetação em volta da catedral: eixo da fachada sem árvores e copas podadas de até 4 m, "
                    "estimados pelas fotos de 2019 e 2024")


if __name__ == "__main__":
    main()
