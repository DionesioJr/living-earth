import numpy as np

from plant_meshes import BLOOM, LEAF, Mesh, blade, card, stem
from plant_shrubs import PERIWINKLE, PERIWINKLE_FLOWER, SPRIG_LAYER, VIOLET, WHITE, WHOLE, YELLOW, facing, unit

GREEN_LEAF = (0.35, 0.795, 0.61, 0.97)
DRY_LEAF = (0.145, 0.43, 0.29, 0.725)


def ground(rng, radius: float) -> np.ndarray:
    angle = rng.uniform(0, 2 * np.pi)
    reach = radius * np.sqrt(rng.uniform())
    return np.array([reach * np.cos(angle), reach * np.sin(angle), 0.0])


def rosette(rng, level: int, count: int, radius: float, long: float, lift: tuple) -> Mesh:
    mesh = Mesh.empty()
    for _ in range(max(3, round(count * (1.0, 0.4, 0.15)[level]))):
        root = ground(rng, radius) + [0, 0, rng.uniform(*lift)]
        size = long * rng.uniform(0.7, 1.3) * (1.0, 1.5, 2.5)[level]
        mesh += card(PERIWINKLE, GREEN_LEAF, root, rng.uniform(0, 6.3), rng.uniform(0.0, 0.8), size, size * 0.6,
                     0.4, 1, LEAF, 0, 0.2)
    return mesh


def flowering_stems(rng, level: int, count: int, radius: float, height: tuple, petals: float, tint: int,
                    leaves: float, center: int = 0) -> Mesh:
    mesh = Mesh.empty()
    for _ in range(max(2, round(count * (1.0, 0.5, 0.25)[level]))):
        root = ground(rng, radius * 0.5)
        top = root + ground(rng, radius) + [0, 0, rng.uniform(*height)]
        mesh += stem([root, (root + top) / 2 + [0, 0, 0.03], top], 0.003 * (1.0, 1.6, 2.8)[level], 0, 1)
        if leaves and level < 2:
            for share in (0.35, 0.6, 0.82):
                place = root + (top - root) * share
                mesh += card(PERIWINKLE, GREEN_LEAF, place, rng.uniform(0, 6.3), rng.uniform(0.1, 0.9), leaves,
                             leaves * 0.55, 0.4, 1, LEAF, 0, 0.2)
        grown = petals * (1.0, 1.35, 2.2)[level]
        out = unit(np.array([0, 0, 1.0]) + rng.normal(0, 0.35, 3))
        mesh += facing(PERIWINKLE, PERIWINKLE_FLOWER, top, out, grown, BLOOM, tint, 0.22)
        if center and level == 0:
            mesh += facing(PERIWINKLE, PERIWINKLE_FLOWER, top + out * 0.008, out, grown * 0.38, BLOOM, center, 0.1)
    return mesh


def chanana_level(sources, rng, variant: int, level: int) -> Mesh:
    mesh = rosette(rng, level, 14, 0.16, 0.07, (0.02, 0.2))
    tint = (WHITE, YELLOW)[variant % 2]
    return mesh + flowering_stems(rng, level, 11 + variant * 3, 0.2, (0.2, 0.42), 0.062, tint, 0.065, YELLOW)


def gervao_level(sources, rng, variant: int, level: int) -> Mesh:
    mesh = rosette(rng, level, 26, 0.18, 0.08, (0.02, 0.26))
    for _ in range(max(2, round((9 + variant * 3) * (1.0, 0.5, 0.25)[level]))):
        root = ground(rng, 0.1)
        top = root + ground(rng, 0.22) + [0, 0, rng.uniform(0.4, 0.68)]
        mesh += stem([root, (root + top) / 2, top], 0.0035 * (1.0, 1.6, 2.8)[level], 0, 1)
        for share in np.linspace(0.74, 1.0, (8, 3, 1)[level]):
            place = root + (top - root) * share
            out = unit(rng.normal(0, 1, 3) + [0, 0, 0.6])
            mesh += facing(PERIWINKLE, PERIWINKLE_FLOWER, place + out * 0.008, out, 0.026 * (1.0, 1.7, 3.4)[level],
                           BLOOM, VIOLET, 0.2)
    return mesh


def daisy_level(sources, rng, variant: int, level: int) -> Mesh:
    mesh = rosette(rng, level, 16, 0.2, 0.065, (0.0, 0.06))
    return mesh + flowering_stems(rng, level, 14 + variant * 4, 0.24, (0.1, 0.27), 0.038, WHITE, 0.0, YELLOW)


def sward_level(sources, rng, variant: int, level: int) -> Mesh:
    mesh = Mesh.empty()
    count, segments, width = ((30, 2, 0.008), (11, 1, 0.016), (5, 1, 0.036))[level]
    for _ in range(count):
        root = ground(rng, 0.27)
        heading = rng.uniform(0, 2 * np.pi)
        tone = int(rng.choice(((0, 0, 0, 1), (0, 0, 1, 2), (0, 1, 1, 2))[variant]))
        mesh += blade(tuple(root), heading, rng.uniform(0.05, 0.17 + 0.03 * variant), rng.uniform(0.15, 0.9),
                      rng.uniform(0.4, 1.6), width * rng.uniform(0.7, 1.3), segments, tone)
    if level == 0:
        for index in range(7):
            root = ground(rng, 0.3) + [0, 0, rng.uniform(0.008, 0.06)]
            size = rng.uniform(0.04, 0.085)
            rectangle = DRY_LEAF if index < 3 + variant else GREEN_LEAF
            mesh += card(PERIWINKLE, rectangle, root, rng.uniform(0, 6.3), rng.uniform(-0.1, 0.5), size,
                         size * 0.6, 0.3, 1, LEAF, 0, 0.15)
    return mesh
