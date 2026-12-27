import json
import tempfile
import unittest
import zlib
from pathlib import Path

from marco_common import Tiles


def block(folder: Path, objects: list) -> None:
    path = folder / "1" / "1.bin"
    path.parent.mkdir(parents=True)
    path.write_bytes(zlib.compress(json.dumps({"objects": objects}).encode()))


class RefinedBlocks(unittest.TestCase):
    def test_pieces_that_replaced_surveyed_ones_come_back_as_the_surveyed_kind(self):
        with tempfile.TemporaryDirectory() as name:
            block(Path(name), [
                {"kind": "drum_figure", "point": [1.0, 2.0], "heading": 280.0, "src": "marco"},
                {"kind": "granite_bench", "point": [1.0, 2.0], "heading": 30.0, "src": "marco"},
                {"kind": "totem_egg", "point": [1.0, 2.0], "heading": 0.0, "src": "marco", "raise_m": 1.3},
                {"kind": "drum", "point": [1.0, 2.0], "heading": 0.0, "src": "marco"},
                {"kind": "lamp", "point": [1.0, 2.0], "heading": 0.0},
            ])
            kinds = [item["kind"] for item in Tiles(Path(name)).every("objects")]
        self.assertEqual(kinds, ["statue", "bench", "statue", "lamp"])


if __name__ == "__main__":
    unittest.main()
