# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "shapely==2.1.2"]
# ///
import unittest

import numpy as np

from axis import tapered, wanted_shift
from split import split_at_junctions
from widths import floor_of, smoothed, width_within


def street(identity: int, points: list, kind: str = "residential", **changes) -> dict:
    base = {"id": identity, "name": "Rua", "class": kind, "bridge": False, "tunnel": False, "oneway": False,
            "layer": 0, "width": None, "points": points, "marks": {}}
    return base | changes


class Width(unittest.TestCase):
    def test_width_leaves_a_sidewalk_on_each_side_and_never_grows(self):
        self.assertAlmostEqual(width_within(6.0, 2.8, 7.0), 4.2)
        self.assertEqual(width_within(20.0, 2.8, 7.0), 7.0)
        self.assertEqual(width_within(2.0, 2.8, 7.0), 2.8)

    def test_floor_follows_class_and_lanes(self):
        self.assertEqual(floor_of(street(1, [], "service")), 2.8)
        self.assertEqual(floor_of(street(1, [], "primary")), 6.0)
        self.assertAlmostEqual(floor_of(street(1, [], marks={"lanes": 2})), 5.4)

    def test_neighbouring_pieces_change_by_at_most_one_metre(self):
        widths = smoothed([3.0, 7.0, 7.0], [3.0, 2.8, 2.8], [(0, 1), (1, 2)])
        self.assertEqual(widths, [3.0, 4.0, 5.0])

    def test_a_piece_with_evidence_is_not_narrowed_past_it(self):
        self.assertEqual(smoothed([3.0, 7.0], [3.0, 5.5], [(0, 1)]), [3.0, 5.5])


class Axis(unittest.TestCase):
    def test_the_axis_moves_away_from_the_front_only_when_the_other_side_has_room(self):
        shift = wanted_shift(np.array([1.0, 1.0, np.inf]), np.array([5.0, 1.0, 0.5]), 2.0)
        self.assertEqual(shift.tolist(), [-1.0, 0.0, 1.5])

    def test_shared_nodes_stay_and_the_shift_ramps_up_to_them(self):
        offsets = np.zeros((4, 2))
        offsets[1:3, 1] = 2.0
        result = tapered(offsets, np.array([4.0, 4.0, 4.0]), np.array([True, False, False, True]))
        self.assertEqual(result[:, 1].tolist(), [0.0, 1.0, 1.0, 0.0])


class Split(unittest.TestCase):
    def test_a_way_is_cut_where_another_car_street_meets_it(self):
        avenue = street(1, [(0.0, 0.0), (0.001, 0.0), (0.002, 0.0)])
        side = street(2, [(0.001, 0.0), (0.001, 0.001)])
        footway = street(3, [(0.001, 0.0), (0.001, -0.001)], "path")
        pieces = split_at_junctions([avenue, side])
        self.assertEqual([piece["id"] for piece in pieces], [1, 1, 2])
        self.assertAlmostEqual(pieces[1]["from_m"], 110.2, delta=0.5)
        self.assertEqual(len(split_at_junctions([avenue, footway])), 2)


if __name__ == "__main__":
    unittest.main()
