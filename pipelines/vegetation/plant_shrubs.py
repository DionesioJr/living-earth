import numpy as np

from plant_meshes import BLOOM, LEAF, Mesh, card, stem

PERIWINKLE_FLOWER = (0.29, 0.245, 0.525, 0.50)
WHOLE = (0.0, 0.0, 1.0, 1.0)
PERIWINKLE = 10
SPRIG_LAYER = 14
WOOD = 3
RED, MAGENTA, WHITE, YELLOW, ORANGE, VIOLET, PINK = 1, 2, 3, 4, 5, 6, 7
PLAIN, SILVER, DARK, PARCHED = 0, 1, 2, 3
CARD_GROWTH = (1.0, 1.75, 3.1)


def unit(vector) -> np.ndarray:
    return vector / (np.linalg.norm(vector) + 1e-9)


def lobes_of(rng, radius: float, height: float, count: int) -> list:
    lobes = [(np.array([0.0, 0.0, height * 0.45]), radius * 0.72)]
    for index in range(count):
        angle = index * 2.39996 + rng.uniform(-0.4, 0.4)
        out = radius * rng.uniform(0.35, 0.68)
        center = np.array([np.cos(angle) * out, np.sin(angle) * out, height * rng.uniform(0.25, 0.68)])
        lobes.append((center, radius * rng.uniform(0.34, 0.52)))
    return lobes


def on_lobe(rng, lobe: tuple, depth: float) -> tuple:
    center, radius = lobe
    out = rng.normal(0, 1, 3)
    out[2] = abs(out[2]) if rng.uniform() < 0.82 else -abs(out[2]) * 0.5
    out = unit(out)
    place = center + out * radius * depth
    place[2] = max(place[2], 0.05)
    return place, out


def facing(layer: int, rectangle, place, out, size: float, material: int, tint: int, fold: float) -> Mesh:
    angle = float(np.arccos(np.clip(out[2], -1, 1)))
    heading = float(np.arctan2(-out[1], -out[0]))
    along = np.array([np.cos(heading) * np.cos(angle), np.sin(heading) * np.cos(angle), np.sin(angle)])
    return card(layer, rectangle, place - along * size / 2, heading, angle, size, size, 0.25, 1, material, tint, fold)


def foliage(rng, level: int, lobes: list, count: int, size: float, tint: int) -> Mesh:
    mesh = Mesh.empty()
    kept = max(8, round(count * (1.0, 0.27, 0.08)[level]))
    areas = np.array([radius ** 2 for _, radius in lobes])
    owners = rng.choice(len(lobes), kept, p=areas / areas.sum())
    for index, owner in enumerate(owners):
        is_inner = index % 5 == 0
        place, out = on_lobe(rng, lobes[owner], 0.55 if is_inner else rng.uniform(0.82, 1.08))
        tilted = unit(out + rng.normal(0, 0.45, 3))
        leaf = facing(SPRIG_LAYER, WHOLE, place, tilted, size * CARD_GROWTH[level] * rng.uniform(0.75, 1.25),
                      LEAF, tint, 0.22)
        leaf.normal = np.tile(unit(out * 0.8 + [0, 0, 0.45]), (len(leaf.position), 1))
        mesh += leaf
    return mesh


def trunks(level: int, lobes: list, thickness: float) -> Mesh:
    mesh = Mesh.empty()
    for center, _ in lobes[1:(7, 4, 2)[level]]:
        mesh += stem([np.zeros(3), center * [0.35, 0.35, 0.5], center], thickness, WOOD, 2 if level == 0 else 1)
    return mesh


def heads(rng, level: int, lobes: list, count: int, florets: int, size: float, spread: float, tints: tuple) -> Mesh:
    mesh = Mesh.empty()
    for _ in range(max(3, round(count * (1.0, 0.45, 0.16)[level]))):
        place, out = on_lobe(rng, lobes[rng.integers(len(lobes))], 1.12)
        tint = int(rng.choice(tints))
        for _ in range(max(1, round(florets * (1.0, 0.4, 0.2)[level]))):
            near = place + rng.normal(0, spread, 3)
            mesh += facing(PERIWINKLE, PERIWINKLE_FLOWER, near, unit(out + [0, 0, 1.1] + rng.normal(0, 0.3, 3)),
                           size * (1.0, 1.6, 2.6)[level] * rng.uniform(0.8, 1.2), BLOOM, tint, 0.2)
    return mesh


def bush(rng, level: int, radius: float, height: float, cards: int, leaf: float, tint: int) -> tuple:
    lobes = lobes_of(rng, radius, height, 7)
    return lobes, foliage(rng, level, lobes, cards, leaf, tint) + trunks(level, lobes, 0.012 * (1.0, 1.4, 2.0)[level])


def shrub_level(sources, rng, variant: int, level: int) -> Mesh:
    return bush(rng, level, 0.56 + 0.09 * variant, 0.8 + 0.2 * variant, 430, 0.17, PLAIN)[1]


def silver_shrub_level(sources, rng, variant: int, level: int) -> Mesh:
    lobes, mesh = bush(rng, level, 0.48 + 0.08 * variant, 0.62 + 0.16 * variant, 340, 0.15, SILVER)
    return mesh


def dark_shrub_level(sources, rng, variant: int, level: int) -> Mesh:
    return bush(rng, level, 0.64 + 0.12 * variant, 0.95 + 0.28 * variant, 500, 0.18, DARK)[1]


def dry_shrub_level(sources, rng, variant: int, level: int) -> Mesh:
    lobes, mesh = bush(rng, level, 0.46 + 0.08 * variant, 0.7 + 0.15 * variant, 190, 0.15, PARCHED)
    for _ in range((26, 10, 4)[level]):
        place, out = on_lobe(rng, lobes[rng.integers(len(lobes))], rng.uniform(1.0, 1.35))
        mesh += stem([place * [0.3, 0.3, 0.45], place * 0.75, place], 0.004 * (1.0, 1.8, 3.0)[level], WOOD, 1)
    return mesh


def white_bush_level(sources, rng, variant: int, level: int) -> Mesh:
    lobes, mesh = bush(rng, level, 0.45 + 0.1 * variant, 0.6 + 0.12 * variant, 300, 0.14, SILVER)
    return mesh + heads(rng, level, lobes, 70, 4, 0.035, 0.022, (WHITE,))


def hibiscus_level(sources, rng, variant: int, level: int) -> Mesh:
    lobes, mesh = bush(rng, level, 0.75 + 0.1 * variant, 1.35 + 0.2 * variant, 520, 0.2, DARK)
    return mesh + heads(rng, level, lobes, 24, 1, 0.1, 0.0, (RED,))


def bougainvillea_level(sources, rng, variant: int, level: int) -> Mesh:
    lobes, mesh = bush(rng, level, 0.95 + 0.15 * variant, 1.35 + 0.2 * variant, 480, 0.22, PLAIN)
    return mesh + heads(rng, level, lobes, 46, 9, 0.065, 0.075, (MAGENTA,))


def lantana_level(sources, rng, variant: int, level: int) -> Mesh:
    lobes, mesh = bush(rng, level, 0.34 + 0.07 * variant, 0.48 + 0.1 * variant, 130, 0.12, PLAIN)
    tints = ((ORANGE, ORANGE, YELLOW), (PINK, PINK, YELLOW), (ORANGE, RED, YELLOW))[variant]
    return mesh + heads(rng, level, lobes, 38, 6, 0.028, 0.016, tints)
