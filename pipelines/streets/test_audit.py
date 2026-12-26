# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2", "numpy>=2"]
# ///
import csv
import tempfile
import unittest
from pathlib import Path

import audit_paths
import checklist
from audit_context import check_rail, check_sidewalk, check_surface, check_water, same_name, steep_stretches, wet_runs
from audit_obstacles import cell_overlap, check_buildings, check_objects, facade_gap, intrusions, trees_per_cell
from audit_report import fill_row, status_text, write_checklist
from audit_rules import RULES, grade, penalty, problem
from audit_sources import Lines, Points, is_street, point_kinds
from audit_tiles import Building, Network, Piece
from shapely.geometry import LineString, box


class Flat:
    def degrees(self, point):
        return [round(point[0] / 111_000, 7), round(point[1] / 111_000, 7)]


class Town:
    projection = Flat()

    def __init__(self, buildings=(), river=None, tracks=()):
        self.standing, self.river, self.tracks = list(buildings), river, list(tracks)

    def buildings(self, area):
        return [building for building in self.standing if area.intersects(building.shape)]

    def river_wet(self, point):
        return self.river is not None and self.river[0] <= point[0] <= self.river[1]

    def raster_wet(self, point):
        return False

    def rail(self, bounds):
        return self.tracks

    def drawn(self, area):
        return [("lamp", (50, 1)), ("lamp", (50, 4)), ("stop_sign", (20, 0))]


def street(line=((0, 0), (100, 0)), half=3.5, kind="residential", bridge=False, marks=None, identity=1):
    return Piece(identity, "Rua Teste", kind, LineString(line), half, bridge, False, 0, marks or {})


def house(west, south, east, north, identity="casa", measured=False):
    return Building(identity, box(west, south, east, north), measured)


class Obstacles(unittest.TestCase):
    def test_building_over_the_road_and_over_the_sidewalk(self):
        found = intrusions(LineString([(0, 0), (100, 0)]), 3.5,
                           [house(10, 2, 20, 9, "road"), house(40, 4, 50, 9, "walk"), house(60, 8, 70, 12, "clear")])
        self.assertEqual([(zone, building.id) for zone, building, _, _ in found],
                         [("road", "road"), ("sidewalk", "walk")])
        self.assertAlmostEqual(found[0][2], 10, delta=4)

    def test_touching_the_kerb_is_not_an_intrusion(self):
        found = intrusions(LineString([(0, 0), (100, 0)]), 3.5, [house(10, 4.3, 20, 9)])
        self.assertEqual(found, [])

    def test_bridge_is_not_checked_for_buildings(self):
        problems, _ = check_buildings([street(bridge=True)], Town([house(10, 0, 20, 9)]))
        self.assertEqual([item for item in problems if item], [])

    def test_facade_gap_is_the_distance_between_both_sides(self):
        town = Town([house(0, 4, 100, 9, "north"), house(0, -10, 100, -5, "south")])
        self.assertAlmostEqual(facade_gap(LineString([(0, 0), (100, 0)]), town), 9, places=3)

    def test_posts_and_signs_inside_the_road(self):
        road = street()
        poles, signs = check_objects([road], {1}, Network([road]), Town())
        self.assertEqual((poles["count"], signs["count"]), (1, 1))

    def test_tree_cell_overlap(self):
        line = LineString([(0, 0), (100, 0)])
        self.assertEqual(cell_overlap(line, 3.0, (10, 2.4), (4.8, 4.8)), 1.0)
        self.assertEqual(cell_overlap(line, 3.0, (10, 30), (4.8, 4.8)), 0.0)

    def test_taller_trees_are_fewer_per_cell(self):
        self.assertGreater(trees_per_cell(4, 0, 23), trees_per_cell(20, 0, 23))


class Context(unittest.TestCase):
    def test_water_without_bridge(self):
        town = Town(river=(40, 60))
        [found] = check_water([street()], town)
        self.assertEqual(found["count"], 1)
        self.assertEqual(check_water([street(bridge=True)], town), [None])

    def test_rail_needs_a_marked_level_crossing(self):
        town = Town(tracks=[LineString([(50, -20), (50, 20)])])
        [found] = check_rail([street()], town, Points([]))
        self.assertEqual(found["kind"], "rail_without_crossing")
        self.assertEqual(check_rail([street()], town, Points([("level_crossing", 1, (50, 0))])), [None])

    def test_unpaved_street_drawn_as_asphalt(self):
        info = {"name": "Rua Teste", "key": "teste", "paved": "N", "id": 7}
        city = Lines([(LineString([(0, 1), (100, 1)]), info)])
        problems, measured = check_surface([street()], "Rua Teste", city, Flat())
        self.assertEqual([item["kind"] for item in problems if item], ["dirt_drawn_paved"])
        self.assertEqual(measured["surface"]["city"], 1.0)
        problems, _ = check_surface([street(marks={"surface": "dirt"})], "Rua Teste", city, Flat())
        self.assertEqual([item for item in problems if item], [])

    def test_sidewalk_known_from_mapped_way(self):
        nothing, beside = Lines([]), Lines([(LineString([(0, 6), (100, 6)]), {"id": 1})])
        self.assertIsNotNone(check_sidewalk([street()], {}, nothing)[0][0])
        self.assertIsNone(check_sidewalk([street()], {}, beside)[0][0])

    def test_terrain_step(self):
        self.assertEqual(steep_stretches([0.0] * 10, 10.0), [])
        self.assertEqual(len(steep_stretches([0, 0, 0, 0, 15, 15, 15, 15, 15, 15], 10.0)), 1)

    def test_wet_runs(self):
        self.assertEqual(wet_runs([False, True, True, False, True]), [(1, 2), (4, 1)])

    def test_abbreviated_names_match(self):
        self.assertTrue(same_name("n s do carmo", "nossa senhora do carmo"))
        self.assertTrue(same_name("aluizio periquito", "aluisio periquito"))
        self.assertFalse(same_name("giratoria", "doze de setembro"))

    def test_rivers_and_beaches_of_the_register_are_not_streets(self):
        self.assertFalse(is_street("Rio Capibaribe"))
        self.assertFalse(is_street("Praia do Pina"))
        self.assertTrue(is_street("Rua Rio Jordão"))

    def test_osm_points(self):
        self.assertEqual(point_kinds({"highway": "crossing", "crossing": "zebra"}), ["crossing"])
        self.assertEqual(point_kinds({"highway": "crossing", "crossing": "unmarked"}), [])
        self.assertEqual(point_kinds({"amenity": "waste_basket"}), ["waste_bin"])
        self.assertEqual(point_kinds({"railway": "level_crossing"}), ["level_crossing"])


class Grades(unittest.TestCase):
    def test_every_rule_has_a_threshold_and_a_capped_penalty(self):
        for name, rule in RULES.items():
            self.assertTrue(rule.threshold)
            self.assertEqual(penalty(name, rule.fewest / 2), 0.0)
            self.assertEqual(penalty(name, rule.full_at * 10), rule.weight)

    def test_grade_never_goes_below_zero(self):
        self.assertEqual(grade([]), 100)
        self.assertEqual(grade([{"penalty": 80}, {"penalty": 80}]), 0)
        self.assertIsNone(problem("pole_in_road", 0))

    def test_status_counts_problems_and_data_gaps(self):
        self.assertEqual(status_text([]), "Checagem automática: sem problema")
        self.assertEqual(status_text([{"kind": "pole_in_road"}, {"kind": "width_assumed"}]),
                         "Checagem automática: 1 problema, 1 lacuna de dado")

    def test_rows_checked_by_a_person_are_kept(self):
        row = {"Situação": "Conferida, com diferenças", "Conferida em": "25/12/2026", "Diferenças": "cor"}
        self.assertEqual(fill_row(row, {"grade": 10, "problems": []}, "26/12/2026"), row)

    def test_checklist_generator_keeps_the_filled_columns(self):
        with tempfile.TemporaryDirectory() as folder:
            source, target = Path(folder) / "in.csv", Path(folder) / "out.csv"
            with source.open("w", encoding="utf-8-sig", newline="") as content:
                writer = csv.writer(content, delimiter=";")
                writer.writerow(checklist.HEADER)
                writer.writerow(["1", "0,04", "Rua A", "Bairro", "Recife", "10", "-8", "-34", "A conferir", "", ""])
            write_checklist(source, target, {("Rua A", "Bairro", "Recife"): {"grade": 90, "problems": []}})
            original, checklist.CHECKLIST = checklist.CHECKLIST, target
            try:
                kept = checklist.read_progress()
            finally:
                checklist.CHECKLIST = original
        self.assertEqual(kept["Rua A", "Bairro", "Recife"][0], "Checagem automática: sem problema")
        self.assertEqual(kept["Rua A", "Bairro", "Recife"][2], "nota 90")


if __name__ == "__main__":
    unittest.main()
