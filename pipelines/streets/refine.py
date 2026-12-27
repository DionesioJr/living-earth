import sys
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1] / "city_details"))

from street_index import plain

from axis import move_axes, remaining_intrusions
from fronts import Fronts
from paving_register import Register, apply_register
from regions import REGIONS_DIR
from register import register_path, times_path
from split import split_at_junctions
from widths import narrow_streets


def refine(region: str, streets: list[dict]) -> tuple[list[dict], dict]:
    buildings = REGIONS_DIR / region / "buildings"
    if not buildings.is_dir():
        return streets, {}
    for street in streets:
        street["points"] = [tuple(point) for point in street["points"]]
    pieces = split_at_junctions(streets)
    report = {}
    if register_path(region).exists():
        report["surface"] = apply_register(pieces, Register(register_path(region), times_path(region), plain))
    fronts = Fronts(buildings)
    report["width"] = narrow_streets(pieces, fronts)
    report["axis"] = move_axes(pieces, fronts)
    report["buildings_left_on_carriageway"] = remaining_intrusions(pieces, fronts)
    return pieces, report
