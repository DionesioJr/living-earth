import math

NEAR, MIDDLE, FAR = "near", "middle", "far"


def part(kind: str, material: str, color: str, *, reach: str = FAR, solid: bool = False,
         lean: float = 0.0, floating: bool = False, **shape) -> dict:
    return {"kind": kind, "material": material, "color": color, "reach": reach,
            "is_solid": solid, "is_floating": floating, "lean": lean, **shape}


def box(u, v, z, color: str, material: str = "matte", **options) -> dict:
    return part("box", material, color, u=list(u), v=list(v), z=list(z), **options)


def rectangle(u, v) -> list:
    return [[u[0], v[0]], [u[1], v[0]], [u[1], v[1]], [u[0], v[1]]]


def loft(bottom: list, z: float, top: list, color: str, **options) -> dict:
    return part("loft", "matte", color, bottom=bottom, z=z, top=top, **options)


def to_local(anchor, heading: float, point) -> list:
    metres_per_degree = 111_320.0
    east = (point[0] - anchor[0]) * metres_per_degree * math.cos(math.radians(anchor[1]))
    north = (point[1] - anchor[1]) * 110_574.0
    sine, cosine = math.sin(math.radians(heading)), math.cos(math.radians(heading))
    return [round(east * sine + north * cosine, 2), round(east * cosine - north * sine, 2)]
