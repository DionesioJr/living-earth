import math

FAR, NEAR = "far", "near"
CONCRETE = "#b9b5aa"
WHITE = "#e8e6df"
SOAPSTONE = "#c9c9bd"
STADIUM = "#d3d1ca"


def part(kind: str, color: str, material: str = "matte", reach: str = FAR, solid: bool = True, **shape) -> dict:
    return {"kind": kind, "material": material, "color": color, "reach": reach, "is_solid": solid,
            "is_floating": False, "lean": 0.0, **shape}


def box(u, v, z, color: str, **options) -> dict:
    return part("box", color, u=[round(x, 2) for x in u], v=[round(x, 2) for x in v],
                z=[round(x, 2) for x in z], **options)


def loft(bottom: list, z: float, top: list, color: str, **options) -> dict:
    return part("loft", color, bottom=[[round(a, 2) for a in p] for p in bottom], z=round(z, 2),
                top=[[round(a, 2) for a in p] for p in top], **options)


def rectangle(u0, u1, v0, v1) -> list:
    return [[u0, v0], [u1, v0], [u1, v1], [u0, v1]]


def christ() -> list:
    parts = [box((-7, 7), (-9, 9), (-26, 0), "#8d8a80"), box((-4.5, 4.5), (-5, 5), (0, 8), "#55544f")]
    robe = [(8.0, 3.2, 4.2), (16.0, 2.5, 3.4), (26.0, 2.3, 3.8), (31.0, 1.9, 4.6)]
    for (low, depth, half), (high, next_depth, next_half) in zip(robe, robe[1:]):
        parts.append(loft(rectangle(-depth, depth, -half, half), low,
                          [[u, v, high] for u, v in rectangle(-next_depth, next_depth, -next_half, next_half)],
                          SOAPSTONE))
    for side in (-1, 1):
        inner, outer = 3.0 * side, 14.0 * side
        parts.append(loft([[-1.6, inner], [1.6, inner], [0.9, outer], [-0.9, outer]], 28.6,
                          [[-1.6, inner, 31.6], [1.6, inner, 31.6], [0.9, outer, 31.0], [-0.9, outer, 31.0]],
                          SOAPSTONE))
        parts.append(box((-0.7, 0.7), sorted((outer, outer + 1.6 * side)), (29.3, 30.8), SOAPSTONE))
    parts.append(part("drum", SOAPSTONE, at=[0.2, 0.0], radius=[0.9, 0.9], z=[31.0, 32.2], sides=10))
    parts.append(part("drum", SOAPSTONE, at=[0.4, 0.0], radius=[1.7, 1.3], z=[32.2, 35.6], sides=12))
    parts.append(part("drum", SOAPSTONE, at=[0.4, 0.0], radius=[1.3, 0.5], z=[35.6, 38.0], sides=12))
    return parts


def arches(length: float, bays: int = 42) -> list:
    parts = []
    bay = length / bays
    pier, half_depth = 2.0, 2.4
    tiers = ((-2.0, 8.6), (8.6, 17.0))
    steps = 6
    for index in range(bays + 1):
        u = -length / 2 + index * bay
        parts.append(box((u - pier / 2, u + pier / 2), (-half_depth, half_depth), (-2.0, 17.0), WHITE))
    for index in range(bays):
        start = -length / 2 + index * bay + pier / 2
        span = bay - pier
        radius = span / 2
        for _, top in tiers:
            spring = top - radius - 0.9
            for step in range(steps):
                u0, u1 = start + span * step / steps, start + span * (step + 1) / steps
                middle = (u0 + u1) / 2 - (start + radius)
                rise = math.sqrt(max(radius * radius - middle * middle, 0.0))
                parts.append(box((u0, u1), (-half_depth, half_depth), (spring + rise, top), WHITE, solid=False))
    for low in (8.4, 16.8):
        parts.append(box((-length / 2 - 1, length / 2 + 1), (-half_depth - 0.3, half_depth + 0.3),
                         (low, low + 0.45), "#d8d5cb"))
    for side in (-1, 1):
        parts.append(box((-length / 2 - 1, length / 2 + 1), sorted((side * 2.2, side * 2.6)), (17.25, 18.2), WHITE,
                         reach=NEAR))
    return parts


def museum_width(share: float) -> float:
    return 8.0 + 17.0 * math.sin(math.pi * min(max(share, 0.02), 0.98)) ** 0.7


def museum(length: float = 250.0) -> list:
    parts = []
    count = 14
    start = -length / 2 + 25.0
    body = length - 50.0
    for index in range(count):
        u0, u1 = start + body * index / count, start + body * (index + 1) / count
        w0, w1 = museum_width(index / count) * 0.72, museum_width((index + 1) / count) * 0.72
        parts.append(loft([[u0, -w0 * 0.75], [u1, -w1 * 0.75], [u1, w1 * 0.75], [u0, w0 * 0.75]], 0.0,
                          [[u0, -w0, 10.0], [u1, -w1, 10.0], [u1, w1, 10.0], [u0, w0, 10.0]], "#dfe2e2"))
        parts.append(box((u0, u1), (-w0 * 0.95, w0 * 0.95), (1.0, 5.0), "#31474f", material="glass"))
    ribs = 38
    for index in range(ribs):
        share = (index + 0.5) / ribs
        u = -length / 2 + length * share
        width = museum_width(share) * 1.25
        low = 11.5 + 2.0 * math.sin(math.pi * share)
        lift = 1.5 + 4.5 * abs(math.sin(math.pi * 3.0 * share))
        thick = length / ribs * 0.55
        for side in (-1, 1):
            parts.append(loft([[u, 0.0], [u + thick, 0.0], [u + thick, side * width], [u, side * width]], low,
                              [[u, 0.0, low + 1.2], [u + thick, 0.0, low + 1.2],
                               [u + thick, side * width, low + lift], [u, side * width, low + lift]], WHITE,
                              solid=False))
        parts.append(box((u, u + length / ribs), (-1.6, 1.6), (low, low + 1.4), "#cfd2d2"))
    for u in (-length / 2 + 30, -40.0, 40.0, length / 2 - 30):
        parts.append(box((u - 0.8, u + 0.8), (-1.2, 1.2), (0.0, 13.0), WHITE))
    return parts


def ellipse(a: float, b: float, angle: float) -> list:
    return [a * math.cos(angle), b * math.sin(angle)]


def ring(a0: float, b0: float, a1: float, b1: float, first: float, last: float) -> list:
    return [ellipse(a0, b0, first), ellipse(a0, b0, last), ellipse(a1, b1, last), ellipse(a1, b1, first)]


def stadium(a: float = 148.0, b: float = 130.0) -> list:
    parts = [box((-52.5, 52.5), (-34, 34), (0.0, 0.35), "#3f7a2e", solid=False)]
    count = 60
    for index in range(count):
        first, last = math.tau * index / count, math.tau * (index + 1) / count
        u, v = ellipse(a, b, first)
        parts.append(part("columns", CONCRETE, at=[[round(u, 2), round(v, 2)]], form="y", z=[0.0, 27.0],
                          radius=0.9, spread=2.2))
        wall = ring(a - 8, b - 8, a - 6, b - 6, first, last)
        parts.append(loft(wall, 0.0, [[x, y, 24.0] for x, y in wall], STADIUM))
        seat = "#d8b52a" if index % 15 < 8 else "#2557a0"
        stand = ring(a - 80, b - 72, a - 10, b - 10, first, last)
        parts.append(loft(stand, 0.5, [[*stand[0], 1.5], [*stand[1], 1.5], [*stand[2], 22.0], [*stand[3], 22.0]],
                          seat))
        roof = ring(a - 70, b - 62, a + 2, b + 2, first, last)
        parts.append(loft(roof, 28.0, [[*roof[0], 30.5], [*roof[1], 30.5], [*roof[2], 29.0], [*roof[3], 29.0]],
                          "#f0efe9", solid=False))
    return parts


def cupola(radius: float, low: float, drum_color: str, color: str) -> list:
    drum_top = low + radius * 0.75
    parts = [part("drum", drum_color, at=[0.0, 0.0], radius=[radius, radius], z=[low - 1.0, drum_top], sides=24)]
    steps = 5
    for step in range(steps):
        first, last = math.pi / 2 * step / steps, math.pi / 2 * (step + 1) / steps
        parts.append(part("drum", color, at=[0.0, 0.0],
                          radius=[round(radius * math.cos(first), 2), round(radius * math.cos(last), 2)],
                          z=[round(drum_top + radius * math.sin(first), 2), round(drum_top + radius * math.sin(last), 2)],
                          sides=24))
    crown = drum_top + radius
    parts.append(part("drum", "#b99a45", at=[0.0, 0.0], radius=[0.6, 0.15], z=[crown - 0.3, crown + radius * 0.5], sides=8))
    return parts
