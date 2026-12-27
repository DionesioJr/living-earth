# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2"]
# ///
import argparse
from pathlib import Path

from pajeu_square import edit_vegetation, open_front

CHURCH = -37.2741845, -7.479847
HEADING = 214.0
REACH_M = 70.0


def main() -> None:
    parser = argparse.ArgumentParser(description="Abre o adro da matriz como a foto mostra.")
    parser.add_argument("--data", type=Path, required=True)
    folder = parser.parse_args().data / "regions/sao_jose_do_egito/vegetation"
    edit_vegetation(folder, *CHURCH, REACH_M, open_front(HEADING, 18.0, 55.0, 12.0, 255),
                    "adro da Igreja Matriz de São José sem árvores à frente, estimado pela foto de 2011")


if __name__ == "__main__":
    main()
