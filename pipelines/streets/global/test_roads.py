import os
import tempfile
import unittest

import numpy as np

import codec
import roads
import verify


def rule(heading, mode=None):
    when = {"heading": heading, "during": None, "using": None, "recognized": None, "mode": mode, "vehicle": None}
    return {"access_type": "denied", "between": None, "when": when}


class Roads(unittest.TestCase):
    def test_a_denied_heading_makes_the_road_one_way(self):
        self.assertEqual(roads.direction_of([rule("backward")]), 1)
        self.assertEqual(roads.direction_of([rule("forward", ["motor_vehicle"])]), -1)
        self.assertEqual(roads.direction_of([rule("backward", ["bicycle"])]), 0)
        self.assertEqual(roads.direction_of(None), 0)

    def test_the_longest_surface_names_the_road(self):
        rules = [{"value": "gravel", "between": [0.0, 0.3]}, {"value": "dirt", "between": [0.3, 1.0]}]
        self.assertEqual(roads.surface_code(rules), roads.SURFACES["dirt"])
        self.assertEqual(roads.surface_code([{"value": "paved", "between": None}]), roads.SURFACES["paved"])
        self.assertEqual(roads.surface_code(None), 0)

    def test_a_bridge_over_part_of_a_road_cuts_it_in_three(self):
        line = np.array([[0, 0], [1000, 0]])
        pieces = roads.split_by_flags(line, [{"values": ["is_bridge"], "between": [0.2, 0.3]}])
        self.assertEqual([bits for _, bits in pieces], [0, roads.BRIDGE, 0])
        self.assertEqual(pieces[1][0][:, 0].tolist(), [200.0, 300.0])

    def test_pieces_of_one_road_are_joined_and_one_way_keeps_its_direction(self):
        key = (0, 0, "BR-101")
        first = np.array([[0, 0], [10, 0]])
        second = np.array([[20, 0], [10, 0]])
        merged = list(roads.chains([(key, first), (key, second)]))
        self.assertEqual(merged[0][1][:, 0].tolist(), [0, 10, 20])
        one_way = (0, roads.ONEWAY, "BR-101")
        self.assertEqual(len(list(roads.chains([(one_way, first), (one_way, second)]))), 2)

    def test_a_line_is_cut_at_cells_and_read_back(self):
        line = np.array([[234_000, 4_885_000], [236_000, 4_885_000], [240_000, 4_885_100]])
        cells = roads.near_records([((2, 0, "Rue"), line)])
        self.assertGreater(len(cells), 1)
        names = {name for parts in cells.values() for _, name in verify.road_names(b"".join(parts))}
        self.assertEqual(names, {"Rue"})

    def test_compaction_joins_the_records_of_a_cell(self):
        with tempfile.TemporaryDirectory() as folder:
            path = os.path.join(folder, "0.bin")
            with open(path, "wb") as target:
                target.write(codec.record(7, b"abc") + codec.record(2, b"x") + codec.record(7, b"def"))
            codec.compact(path)
            with open(path, "rb") as source:
                data = source.read()
            self.assertEqual(data[:4], codec.MAGIC)
            self.assertEqual(codec.compact(path), len(data))


if __name__ == "__main__":
    unittest.main()
