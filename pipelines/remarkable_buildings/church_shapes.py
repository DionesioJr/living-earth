from parts import box, loft, part, rectangle

GLASS = "#3c4a63"


def drum(u: float, v: float, radius: tuple, z: tuple, color: str, sides: int = 8, **options) -> dict:
    return part("drum", "matte", color, at=[u, v], radius=list(radius), z=list(z), sides=sides, **options)


def gable(u: tuple, v: tuple, eave: float, ridge: float, color: str, **options) -> dict:
    middle = (v[0] + v[1]) / 2
    top = [[u[0], middle, ridge], [u[1], middle, ridge], [u[1], middle, ridge], [u[0], middle, ridge]]
    return loft(rectangle(u, v), eave, top, color, **options)


pediment = gable


def front_opening(face: float, v: float, width: float, sill: float, spring: float, apex: float,
                  trim: str, fill: str, material: str = "matte") -> list:
    half, edge = width / 2, width / 2 + 0.22
    near = {"reach": "middle"}
    parts = [
        box((face, face + 0.07), (v - edge, v + edge), (sill, spring), trim, **near),
        box((face, face + 0.12), (v - half, v + half), (sill, spring), fill, material, **near),
    ]
    for depth, reach_v, top, color in ((0.07, edge, apex + 0.3, trim), (0.12, half, apex, fill)):
        crown = [[face, v, top], [face + depth, v, top], [face + depth, v, top], [face, v, top]]
        parts.append(loft(rectangle((face, face + depth), (v - reach_v, v + reach_v)), spring, crown, color, **near))
    return parts


def side_opening(face: float, outward: int, u: float, width: float, sill: float, spring: float, apex: float,
                 trim: str, fill: str, material: str = "matte") -> list:
    half, edge = width / 2, width / 2 + 0.2
    near = {"reach": "middle"}

    def span(depth: float) -> tuple:
        return tuple(sorted((face, face + outward * depth)))

    parts = [
        box((u - edge, u + edge), span(0.07), (sill, spring), trim, **near),
        box((u - half, u + half), span(0.12), (sill, spring), fill, material, **near),
    ]
    for depth, reach_u, top, color in ((0.07, edge, apex + 0.25, trim), (0.12, half, apex, fill)):
        low, high = span(depth)
        crown = [[u, low, top], [u, low, top], [u, high, top], [u, high, top]]
        parts.append(loft(rectangle((u - reach_u, u + reach_u), (low, high)), spring, crown, color, **near))
    return parts


def cross(u: float, v: float, z: float, height: float, color: str) -> list:
    return [
        box((u - 0.07, u + 0.07), (v - 0.07, v + 0.07), (z, z + height), color, reach="middle"),
        box((u - 0.07, u + 0.07), (v - height * 0.3, v + height * 0.3),
            (z + height * 0.6, z + height * 0.72), color, reach="middle"),
    ]
