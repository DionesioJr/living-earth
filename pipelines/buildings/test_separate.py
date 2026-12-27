# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2"]
# ///
import unittest

from separate import METRES_PER_DEGREE, Body, verdict


def body(name: str, west: float, south: float, wide: float, deep: float, height: float | None = 6.0) -> Body:
    corners = [(west, south), (west + wide, south), (west + wide, south + deep), (west, south + deep), (west, south)]
    ring = [[x / METRES_PER_DEGREE, y / METRES_PER_DEGREE] for x, y in corners]
    return Body({"id": name, "height": height, "rings": [ring]}, True, (0.0, 0.0))


class Separate(unittest.TestCase):
    def test_the_same_building_from_two_sources_stays_once(self):
        city, other = body("recife:1", 0, 0, 10, 10), body("a", 0.3, 0.2, 10, 10)
        self.assertEqual(verdict(city, [other])[0], "kept")
        self.assertEqual(verdict(other, [city])[0], "repeated")

    def test_a_tower_rises_from_the_roof_of_its_base(self):
        base, tower = body("a", 0, 0, 40, 40, 8.0), body("b", 10, 10, 12, 12, 60.0)
        self.assertEqual(verdict(base, [tower])[0], "kept")
        decision, height = verdict(tower, [base])
        self.assertEqual(decision, "tower")
        self.assertAlmostEqual(height, 7.4)

    def test_a_part_lower_than_what_surrounds_it_is_hidden(self):
        self.assertEqual(verdict(body("b", 5, 5, 5, 5, 4.0), [body("a", 0, 0, 40, 40, 8.0)])[0], "hidden")

    def test_neighbours_that_overlap_are_cut_only_once(self):
        first, second = body("a", 0, 0, 10, 10), body("b", 8, 0, 10, 10)
        decisions = {verdict(first, [second])[0], verdict(second, [first])[0]}
        self.assertEqual(decisions, {"kept", "trimmed"})
        cut = next(found[1][0] for found in (verdict(first, [second]), verdict(second, [first])) if found[1])
        self.assertAlmostEqual(cut.area, 80.0, delta=0.5)

    def test_neighbours_that_only_touch_are_left_alone(self):
        self.assertEqual(verdict(body("a", 0, 0, 10, 10), [body("b", 10, 0, 10, 10)])[0], "kept")


if __name__ == "__main__":
    unittest.main()
