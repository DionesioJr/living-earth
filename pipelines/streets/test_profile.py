# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "scipy>=1.14"]
# ///
import unittest

import numpy as np

from profile_network import METRES_PER_DEGREE_EAST, Network
from profile_solve import cross_drops, solve

WEST = -34.9
LATITUDE = -8.05


def street(identifier: int, points: list, kind: str = "primary", bridge: bool = False) -> dict:
    return {
        "id": identifier,
        "class": kind,
        "bridge": bridge,
        "tunnel": False,
        "oneway": False,
        "layer": int(bridge),
        "width": None,
        "points": points,
        "marks": {},
    }


def east(metres: float, north: float = 0.0) -> list:
    return [round(WEST + metres / METRES_PER_DEGREE_EAST, 7), round(LATITUDE + north / 110_600, 7)]


def solved(streets: list, ground) -> tuple[Network, np.ndarray]:
    network = Network({(0, 0): {"streets": streets}})
    heights = ground((network.longitude - WEST) * METRES_PER_DEGREE_EAST)
    nothing = np.array([], np.int64)
    return network, solve(network, heights, nothing, nothing.astype(float), lambda _: None)


class Profile(unittest.TestCase):
    def test_a_terrain_step_becomes_a_gentle_ramp_across_two_ways(self):
        streets = [street(1, [east(0), east(200)]), street(2, [east(200), east(400)])]
        network, heights = solved(streets, lambda x: np.where(x < 200, 10.0, 11.0))
        order = np.argsort(network.x)
        grade = np.diff(heights[order]) / np.diff(network.x[order])
        self.assertLess(np.abs(grade).max(), 0.02)
        self.assertLess(np.abs(np.diff(grade) / 8).max(), 1 / 1400)
        self.assertAlmostEqual(float(heights[order][0]), 10.0, delta=0.1)
        self.assertAlmostEqual(float(heights[order][-1]), 11.0, delta=0.1)

    def test_a_side_street_meets_the_avenue_at_its_height(self):
        avenue = street(1, [east(0), east(100), east(200)])
        side = street(2, [east(100), east(100, 100)], "residential")
        network, heights = solved([avenue, side], lambda x: x * 0.03)
        at_junction = np.abs(network.x - network.x.min() - 100) < 0.5
        near = at_junction & (np.abs(network.y - network.y.min()) < 9)
        self.assertLess(float(np.ptp(heights[near])), 0.02)
        self.assertEqual(float(cross_drops(network)[at_junction & (network.y == network.y.min())].max()), 0.0)

    def test_a_hill_stays_a_hill(self):
        streets = [street(1, [east(0), east(600)], "residential")]
        network, heights = solved(streets, lambda x: 40 * np.exp(-(((x - x.min() - 300) / 120) ** 2)))
        self.assertGreater(float(heights.max()), 34.0)


if __name__ == "__main__":
    unittest.main()
