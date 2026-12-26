# /// script
# requires-python = ">=3.11"
# dependencies = ["shapely==2.1.2", "fonttools==4.60.1"]
# ///
import argparse
import json
import math
from pathlib import Path

from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.ttLib import TTFont
from shapely.geometry import Polygon

OUTPUT = Path(__file__).resolve().parents[2] / "crates/earth-core/src/city_details"
CURVE_STEPS = 3
UNIT = 100_000
NAME_BASELINE = 0.459
NAME_SCALE_BY_WIDTH = ("Saturno", 0.090)
NAMES = (
    ("Saturno", 2), ("Urano", 35), ("Netuno", 69), ("Plutão", 100), ("Sol", 137), ("Mercúrio", 170),
    ("Vênus", 201), ("Terra", 232), ("Lua", 269), ("Marte", 300), ("Júpiter", 331),
)
PLATE_RADIUS = 0.027
MOTTO = "DESTE MARCO PARTEM AS DISTÂNCIAS PARA TODAS AS TERRAS DE PERNAMBUCO"
MOTTO_FROM_TO = (197.0, 525.0)
SIGN_TITLE = (("ARTESANATO DE", 0.0, 0.24), ("UNIDADE RECIFE", -3.72, 0.22))
SIGN_WORDS = (("PER", -1.30), ("NAM", -2.25), ("BUCO", -3.20))
SIGN_WORD_CAP = 0.82
SIGN_WIDTH_M = 3.2
SIGN_TINTS = (0, 1, 2, 3, 4, 0, 4, 3, 5, 2)
INK_TINT = 6


class Font:
    def __init__(self, path: Path):
        font = TTFont(path)
        self.glyphs = font.getGlyphSet()
        self.names = font.getBestCmap()
        self.cap_height = font["OS/2"].sCapHeight

    def advance(self, letter: str) -> float:
        return self.glyphs[self.names[ord(letter)]].width

    def width(self, text: str) -> float:
        return sum(map(self.advance, text))

    def outlines(self, letter: str) -> list:
        pen = DecomposingRecordingPen(self.glyphs)
        self.glyphs[self.names[ord(letter)]].draw(pen)
        contours, current = [], []
        for command, points in pen.value:
            if command == "moveTo":
                current = [points[0]]
            elif command == "lineTo":
                current.append(points[0])
            elif command == "qCurveTo":
                controls, end = list(points[:-1]), points[-1]
                for index, control in enumerate(controls):
                    following = end if index == len(controls) - 1 else midpoint(control, controls[index + 1])
                    current += bezier((current[-1], control, following))
            elif command == "curveTo":
                current += bezier((current[-1], *points))
            elif command in ("closePath", "endPath") and len(current) > 2:
                contours.append(current[:-1] if current[0] == current[-1] else current)
        return grouped(contours)


def midpoint(first, second):
    return ((first[0] + second[0]) / 2, (first[1] + second[1]) / 2)


def bezier(controls):
    found = []
    for step in range(1, CURVE_STEPS + 1):
        share, points = step / CURVE_STEPS, list(controls)
        while len(points) > 1:
            points = [((1 - share) * a[0] + share * b[0], (1 - share) * a[1] + share * b[1])
                      for a, b in zip(points, points[1:])]
        found.append(points[0])
    return found


def grouped(contours: list) -> list:
    areas = [Polygon(contour).buffer(0) for contour in contours]
    inside = [[other for other, area in enumerate(areas)
               if other != index and area.area > areas[index].area
               and area.contains(areas[index].representative_point())]
              for index in range(len(contours))]
    shapes = []
    for index, outer in enumerate(contours):
        if len(inside[index]) % 2:
            continue
        holes = [contours[other] for other in range(len(contours))
                 if index in inside[other] and len(inside[other]) == len(inside[index]) + 1]
        shapes.append([outer, *holes])
    return shapes


def straight(font: Font, text: str, centre, baseline: float, scale: float) -> list:
    x = centre - font.width(text) * scale / 2
    shapes = []
    for letter in text:
        if letter != " ":
            shapes += [[[(x + px * scale, baseline + py * scale) for px, py in ring] for ring in shape]
                       for shape in font.outlines(letter)]
        x += font.advance(letter) * scale
    return shapes


def curved(font: Font, text: str, bearing: float, radius: float, scale: float, spacing: float = 0.0,
           inward: bool = False) -> list:
    turn = -1.0 if inward else 1.0
    total = font.width(text) * scale + spacing * (len(text) - 1)
    along = -total / 2
    shapes = []

    def placed(x, y, middle):
        angle = math.radians(bearing) + turn * (middle + x) / radius
        reach = radius + turn * y
        return reach * math.sin(angle), reach * math.cos(angle)

    for letter in text:
        if letter != " ":
            shapes += [[[placed(px * scale, py * scale, along) for px, py in ring] for ring in shape]
                       for shape in font.outlines(letter)]
        along += font.advance(letter) * scale + spacing
    return shapes


def names(font: Font) -> list:
    word, width = NAME_SCALE_BY_WIDTH
    scale = width / font.width(word)
    return [shape for name, bearing in NAMES for shape in curved(font, name, bearing, NAME_BASELINE, scale)]


def plate(font: Font) -> list:
    def sized(cap: float) -> float:
        return cap / font.cap_height

    start, end = MOTTO_FROM_TO
    radius, scale = 0.838, sized(0.084)
    spacing = (math.radians(end - start) * radius - font.width(MOTTO) * scale) / (len(MOTTO) - 1)
    shapes = curved(font, MOTTO, (start + end) / 2, radius, scale, spacing)
    shapes += curved(font, "ANO 2000", 180, 0.685, sized(0.105), 0.008, inward=True)
    shapes += straight(font, "Km 0", 0.0, 0.180, sized(0.068))
    for line, baseline in (("Lat. 08° 03' 45,8'' S", 0.685), ("Long. 34° 52' 14,8'' W", 0.610),
                           ("Alt. 4,700 m", 0.540)):
        shapes += straight(font, line, 0.0, baseline, sized(0.052))
    return [[[(x * PLATE_RADIUS, y * PLATE_RADIUS) for x, y in ring] for ring in shape] for shape in shapes]


def sign(font: Font) -> list:
    found = []
    for text, baseline, cap in SIGN_TITLE:
        found += [(INK_TINT, shape) for shape in straight(font, text, 0.0, baseline, cap / font.cap_height)]
    letter_index = 0
    for word, baseline in SIGN_WORDS:
        scale = min(SIGN_WORD_CAP / font.cap_height, SIGN_WIDTH_M / font.width(word))
        x = -SIGN_WIDTH_M / 2
        stretch = SIGN_WIDTH_M / (font.width(word) * scale)
        for letter in word:
            step = font.advance(letter) * scale * stretch
            tint = SIGN_TINTS[letter_index]
            found += [(tint, shape) for shape in straight(font, letter, x + step / 2, baseline, scale)]
            x += step
            letter_index += 1
    return found


def packed(shapes: list) -> list:
    return [[[[round(x * UNIT), round(y * UNIT)] for x, y in ring] for ring in shape] for shape in shapes]


def main() -> None:
    parser = argparse.ArgumentParser(description="Gera as letras da Rosa dos Ventos e do letreiro como polígonos.")
    parser.add_argument("--script-font", type=Path, required=True, help="PinyonScript-Regular.ttf (OFL)")
    parser.add_argument("--serif-font", type=Path, required=True, help="PT_Serif-Web-Bold.ttf (OFL)")
    parser.add_argument("--sign-font", type=Path, required=True, help="Poppins-Black.ttf (OFL)")
    options = parser.parse_args()
    lettering = {"names": packed(names(Font(options.script_font))), "plate": packed(plate(Font(options.serif_font)))}
    signed = sign(Font(options.sign_font))
    letters = [[tint, shape] for (tint, _), shape in zip(signed, packed([shape for _, shape in signed]))]
    for name, content in (("rose_lettering.json", lettering), ("hall_sign.json", letters)):
        (OUTPUT / name).write_text(json.dumps(content, separators=(",", ":")) + "\n", encoding="utf-8")
    print(f"{len(lettering['names'])} formas nos nomes, {len(lettering['plate'])} na placa, {len(letters)} no letreiro")


if __name__ == "__main__":
    main()
