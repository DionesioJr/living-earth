import math

from parts import FAR, MIDDLE, NEAR, box, loft, part, rectangle

ANCHOR = [-34.875119, -8.069726]
HEADING_DEG = 25.0
OUTLINE_ID = "df0280d3-f7d4-42a7-9b64-d00317175c61"
SOUTH_SHEDS = ["50141887-4c6a-43c1-99c5-6efb3f737a9b", "a961c58a-75f2-48f5-a269-69f354ffb7a9"]

INCLINATION_DEG = 59.0
LEAN = -round(1.0 / math.tan(math.radians(INCLINATION_DEG)), 4)

WHITE = "#eef0ed"
SHADE = "#d9dbd8"
CONCRETE = "#cbc9c2"
GLASS = "#27414b"
RAIL = "#a9d0d4"
METAL = "#8e9496"
PLANKS = "#a98458"
POOL = "#2fa9bd"
PLANTS = "#4f7d37"
SIGN = "#1d2c6b"

SOFFIT_M = 8.0
ROWS = 5
ROW_M = 3.2
ROOF_M = SOFFIT_M + ROWS * ROW_M
FACE_V = 10.9
CELL_DEPTH_M = 1.9
CORE_V = FACE_V - CELL_DEPTH_M - 0.1
GRID_U = (-75.4, 91.4)
END_M = 1.7
END_V = 11.8
ROOF_TOP_M = ROOF_M + 0.6


def at_height(u: float, z: float) -> float:
    return round(u - LEAN * z, 2)


def on_roof(u: float) -> float:
    return at_height(u, ROOF_TOP_M)


def slab() -> list:
    core = box(GRID_U, (-CORE_V, CORE_V), (SOFFIT_M - 0.22, ROOF_M), SHADE, solid=True, lean=LEAN)
    ends = [box(u, (-END_V, END_V), (SOFFIT_M - 0.7, ROOF_M + 1.2), WHITE, solid=True, lean=LEAN)
            for u in ((GRID_U[0] - END_M, GRID_U[0]), (GRID_U[1], GRID_U[1] + END_M))]
    grids = [part("grid", "matte", WHITE, solid=True, lean=LEAN, u=list(GRID_U), face=face * FACE_V,
                  depth=-face * CELL_DEPTH_M, z=SOFFIT_M, rows=ROWS, row_height=ROW_M,
                  cell_width=4.4, fin=0.34, slab=0.42, glass=GLASS, rail=RAIL)
             for face in (1.0, -1.0)]
    stairs = [box((u, u + 4.2), (-12.2, -CORE_V), (0.0, ROOF_M + 0.9), WHITE, solid=True)
              for u in (-44.0, 8.0, 56.0)]
    return [core, *ends, *grids, *stairs]


def signs() -> list:
    faces = ((GRID_U[0] - END_M, "-u"), (GRID_U[1] + END_M, "+u"))
    return [part("sign", "sign", SIGN, reach=MIDDLE, lean=LEAN, text="NOVOTEL",
                 at=[u, 0.0, ROOF_M - 4.0], facing=facing, height=2.5, stroke=0.46)
            for u, facing in faces]


def ground_floor() -> list:
    columns = []
    for v, form, spots in ((7.6, "tree", range(-68, 86, 17)), (-7.6, "y", range(-60, 80, 17))):
        columns.append(part("columns", "matte", CONCRETE, solid=True, at=[[u, v] for u in spots],
                            form=form, z=[-1.0, SOFFIT_M - 0.2], radius=0.62, spread=3.6))
    lobby_u, lobby_v = (-52.0, 34.0), (-5.6, 4.4)
    corners = rectangle(lobby_u, lobby_v)
    glazing = [part("glazing", "glass", "#7fb3bd", solid=True, z=[0.0, SOFFIT_M - 0.25], bay=3.2,
                    frame=METAL, **{"from": corners[index], "to": corners[(index + 1) % 4]})
               for index in range(4)]
    lifts = [box((u, u + 7.0), (-4.0, 1.5), (0.0, SOFFIT_M - 0.25), SHADE, solid=True)
             for u in (-36.0, 16.0)]
    ceiling = box(lobby_u, lobby_v, (SOFFIT_M - 0.3, SOFFIT_M - 0.24), WHITE, "soffit", reach=MIDDLE)
    return [*columns, *glazing, *lifts, ceiling]


def roof() -> list:
    ends = (GRID_U[0] - END_M, GRID_U[1] + END_M)
    deck = box(ends, (-12.0, 12.0), (ROOF_M, ROOF_TOP_M), WHITE, solid=True, lean=LEAN)
    upstands = [box(ends, v, (ROOF_TOP_M, ROOF_TOP_M + 0.35), WHITE, lean=LEAN, reach=MIDDLE)
                for v in ((-12.0, -11.7), (11.7, 12.0))]
    planks = box((on_roof(-42.0), on_roof(38.0)), (-1.0, 7.6), (ROOF_TOP_M, ROOF_TOP_M + 0.08), PLANKS,
                 "planks", reach=MIDDLE)
    pool_u = (on_roof(-24.0), on_roof(20.0))
    basin = box(pool_u, (7.6, 11.9), (ROOF_TOP_M, ROOF_TOP_M + 0.55), WHITE, solid=True)
    water = box((pool_u[0] + 0.3, pool_u[1] - 0.3), (7.9, 11.75),
                (ROOF_TOP_M + 0.55, ROOF_TOP_M + 0.58), POOL, "water")
    edge = [[at_height(ends[0] + 2.0, ROOF_TOP_M), 11.85], [pool_u[0], 11.85]]
    other = [[pool_u[1], 11.85], [at_height(ends[1] - 2.0, ROOF_TOP_M), 11.85]]
    rails = [part("rail", "glass", RAIL, reach=MIDDLE, path=path, z=ROOF_TOP_M + 0.3, height=1.0, frame=METAL)
             for path in (edge, other)]
    pergola_u = (on_roof(22.0), on_roof(38.0))
    posts = part("columns", "matte", WHITE, reach=MIDDLE,
                 at=[[u, v] for u in (pergola_u[0] + 0.3, sum(pergola_u) / 2, pergola_u[1] - 0.3)
                     for v in (-0.4, 7.0)],
                 form="straight", z=[ROOF_TOP_M, ROOF_TOP_M + 3.0], radius=0.14)
    slats = part("slats", "matte", WHITE, reach=MIDDLE, u=list(pergola_u), v=[-0.8, 7.4],
                 z=[ROOF_TOP_M + 3.0, ROOF_TOP_M + 3.25], count=15, width=0.3)
    return [deck, *upstands, planks, basin, water, *rails, posts, slats]


def sails() -> list:
    parts = []
    for u, length, south_m, north_m, v in (
        (-58.0, 10.0, 8.5, 3.6, (-7.0, 3.0)),
        (-38.0, 6.0, 4.0, 7.2, (-8.0, 0.0)),
        (50.0, 12.0, 8.0, 3.4, (-6.0, 5.0)),
    ):
        bottom = rectangle((at_height(u, 0.0), at_height(u + length, 0.0)), v)
        bottom = [[round(point[0], 2), point[1]] for point in bottom]
        start = on_roof(u)
        base = rectangle((start, start + length), v)
        inset = ((1.2, 0.8), (-1.6, 0.8), (-1.6, -0.8), (1.2, -0.8))
        heights = (south_m, north_m, north_m, south_m)
        top = [[round(x + du - LEAN * -rise, 2), y + dv, ROOF_TOP_M + rise]
               for (x, y), (du, dv), rise in zip(base, inset, heights)]
        parts.append(loft(base, ROOF_TOP_M, top, WHITE, solid=True))
    return parts


def annex() -> list:
    parts = []
    for u, v, height in (((-116.0, -96.0), (-8.0, 9.0), 4.2), ((-96.0, -76.0), (-9.0, 8.0), 6.8)):
        inner_u, inner_v = (u[0] + 0.7, u[1] - 0.7), (v[0] + 0.7, v[1] - 0.7)
        parts.append(box(inner_u, inner_v, (0.0, height - 0.5), WHITE, solid=True))
        for face, depth in ((v[1], -0.7), (v[0], 0.7)):
            parts.append(part("grid", "matte", WHITE, solid=True, u=list(u), face=face, depth=depth, z=0.25,
                              rows=1 if height < 5.0 else 2, row_height=(height - 0.5) / (1 if height < 5.0 else 2),
                              cell_width=3.4, fin=0.3, slab=0.4, glass=GLASS, rail=RAIL))
        parts.append(box(u, v, (height - 0.3, height), WHITE, solid=True))
        parts.append(box(inner_u, inner_v, (height, height + 0.45), PLANTS, "plants"))
    parts.append(part("drum", "matte", WHITE, solid=True, at=[-121.0, 0.5], radius=[7.0, 7.0],
                      z=[0.0, 5.4], sides=32))
    parts.append(part("drum", "matte", WHITE, at=[-121.0, 0.5], radius=[7.5, 7.5], z=[5.4, 5.8], sides=32))
    parts.append(part("drum", "plants", PLANTS, at=[-121.0, 0.5], radius=[6.2, 5.4], z=[5.8, 6.3], sides=32))
    return parts


def piers(lines: list) -> list:
    parts = []
    for path in lines:
        length = sum(math.dist(a, b) for a, b in zip(path, path[1:]))
        width = 3.2 if length > 200.0 else 1.9
        parts.append(part("walkway", "planks", PLANKS, reach=MIDDLE, floating=True, path=path, width=width,
                          z=[0.15, 0.5]))
    return parts


def building(pier_lines: list) -> dict:
    return {
        "name": "Novotel Recife Marina",
        "anchor": ANCHOR,
        "heading": HEADING_DEG,
        "base_m": 1.7,
        "replaces": [OUTLINE_ID, *SOUTH_SHEDS],
        "parts": [*slab(), *signs(), *ground_floor(), *roof(), *sails(), *annex(), *piers(pier_lines)],
    }
