from dataclasses import dataclass
from typing import Callable

import numpy as np

from plant_meshes import BLOOM, LEAF, SOLID, Mesh, blade, card, components, stem, thinned

ANTHURIUM_LONG = (0.045, 0.72, 0.72, 0.975)
CALATHEA_LEAF = (0.045, 0.03, 0.42, 0.45)
PERIWINKLE_FLOWER = (0.29, 0.245, 0.525, 0.50)
PERIWINKLE_LEAF = (0.35, 0.795, 0.61, 0.97)
PERIWINKLE_YELLOW = (0.145, 0.43, 0.29, 0.725)
ANTHURIUM = 8
CALATHEA = 9
PERIWINKLE = 10
DRY, GOLD, WOOD, BARK = 1, 2, 3, 4
RED, MAGENTA = 1, 2


STEMS = {}


@dataclass
class Kind:
    name: str
    build: Callable
    variants: int = 3
    budgets: tuple = ((900, 60), (240, 12), (48, 4))
    widening: tuple = (1.6, 2.6, 4.0)
    stiffness: float = 1.0


def around(rng, radius: float) -> tuple:
    angle = rng.uniform(0, 2 * np.pi)
    reach = radius * np.sqrt(rng.uniform())
    return (reach * np.cos(angle), reach * np.sin(angle), 0.0)


def clump_of(sources, name: str, parts: list, rng, count: int, radius: float, scale: tuple) -> Mesh:
    whole = Mesh.empty()
    for index in range(count):
        source = sources[name].mesh(parts[rng.integers(len(parts))])
        move = around(rng, radius) if index else (0.0, 0.0, 0.0)
        whole += source.placed(move, rng.uniform(0, 2 * np.pi), rng.uniform(*scale))
    return whole


def blades(rng, level: int, count: int, radius: float, length: tuple, width: float, droop: tuple,
           lean: tuple, tones: tuple = (0,)) -> Mesh:
    segments = (4, 3, 1)[level]
    kept = max(1, round(count * (1.0, 0.45, 0.14)[level]))
    wider = (1.0, 1.9, 5.0)[level]
    whole = Mesh.empty()
    for _ in range(kept):
        root = around(rng, radius)
        heading = np.arctan2(root[1], root[0]) + rng.uniform(-1.3, 1.3)
        whole += blade(root, heading, rng.uniform(*length), rng.uniform(*lean), rng.uniform(*droop),
                       width * wider * rng.uniform(0.75, 1.25), segments, int(rng.choice(tones)))
    return whole


def seed_stalks(rng, level: int, count: int, radius: float, height: tuple, tone: int) -> Mesh:
    whole = Mesh.empty()
    kept = max(1, round(count * (1.0, 0.6, 0.34)[level]))
    thicker = (1.0, 1.6, 3.0)[level]
    for _ in range(kept):
        root = np.array(around(rng, radius))
        tall = rng.uniform(*height)
        bow = np.array([rng.uniform(-0.12, 0.12), rng.uniform(-0.12, 0.12), 0])
        path = [root, root + bow * 0.3 + [0, 0, tall * 0.55], root + bow + [0, 0, tall]]
        whole += stem(path, 0.0028 * thicker, tone, 1 if level else 2)
        tip = path[-1]
        for seed in range((14, 5, 2)[level]):
            share = seed / (14, 5, 2)[level]
            place = tip - [0, 0, share * 0.14] + bow * 0.04
            whole += blade(place, rng.uniform(0, 2 * np.pi), 0.03 * thicker, rng.uniform(0.3, 1.1), 0.4,
                           0.008 * thicker, 1, tone)
    return whole


def meadow_level(sources, rng, variant: int, level: int) -> Mesh:
    tall = ["grass_medium_01_tall_a_LOD0", "grass_medium_01_tall_b_LOD0", "grass_medium_01_tall_c_LOD0"]
    mesh = blades(rng, level, 34 + variant * 8, 0.11, (0.30, 0.62 + 0.12 * variant), 0.0085, (0.5, 1.8),
                  (0.04, 0.45), (0, 0, 0, 1))
    if level == 0:
        mesh += clump_of(sources, "grass_medium_01", tall, rng, 2, 0.08, (1.3, 1.8))
    if variant == 2:
        mesh += seed_stalks(rng, level, 4, 0.08, (0.65, 0.95), DRY)
    return mesh


def dry_level(sources, rng, variant: int, level: int) -> Mesh:
    mesh = blades(rng, level, 36, 0.12, (0.32, 0.68 + 0.1 * variant), 0.006, (0.4, 1.9), (0.05, 0.6), (1, 1, 2, 0))
    if level == 0:
        mesh += sources["grass_medium_02"].mesh(("grass_medium_02_a", "grass_medium_02_b", "grass_medium_02_c")[variant]
                                               ).placed(scale=1.7, turn=rng.uniform(0, 6))
    mesh += seed_stalks(rng, level, 3 + variant * 2, 0.1, (0.6, 0.92), GOLD)
    return mesh


def tuft_level(sources, rng, variant: int, level: int) -> Mesh:
    mesh = blades(rng, level, 70, 0.21, (0.09, 0.27 + 0.06 * variant), 0.0085, (0.5, 1.6), (0.1, 0.9), (0, 0, 1))
    if level == 0:
        low = ["grass_medium_01_mid_a_LOD0", "grass_medium_01_mid_b_LOD0", "grass_medium_01_small_a_LOD0",
               "grass_medium_01_mid_c_LOD0"]
        mesh += sources["grass_medium_01"].mesh(low[(variant + 1) % 4]).placed(scale=1.15, turn=rng.uniform(0, 6))
    return mesh


def lawn_level(sources, rng, variant: int, level: int) -> Mesh:
    return blades(rng, level, 90, 0.2, (0.03, 0.07), 0.01, (0.2, 1.1), (0.1, 0.8), (0,))


def reeds_level(sources, rng, variant: int, level: int) -> Mesh:
    mesh = blades(rng, level, 26, 0.16, (1.0, 1.9), 0.022, (0.15, 0.9), (0.02, 0.22), (0, 0, 1))
    for _ in range((5, 3, 2)[level]):
        root = np.array(around(rng, 0.14))
        top = root + [rng.uniform(-0.08, 0.08), rng.uniform(-0.08, 0.08), rng.uniform(1.4, 2.0)]
        mesh += stem([root, (root + top) / 2, top], 0.007 * (1, 1.5, 2.5)[level], DRY, 2 if level == 0 else 1)
        mesh += stem([top - [0, 0, 0.22], top - [0, 0, 0.11], top - [0, 0, 0.02]], 0.011, WOOD, 3 - level)
    return mesh


def stems(sources, name: str, part: str, plants: int, budget: int) -> list:
    key = (name, part, budget)
    if key not in STEMS:
        STEMS[key] = [thinned(plant, budget, 10, 7, 1.6) for plant in split(sources[name].mesh(part), plants)]
    return STEMS[key]


def split(mesh: Mesh, plants: int) -> list:
    labels = components(mesh)
    across = np.array([mesh.position[mesh.faces[labels == label]].reshape(-1, 3)[:, 0].mean()
                       for label in range(labels.max() + 1)])
    centers = np.quantile(across, (np.arange(plants) + 0.5) / plants)
    for _ in range(30):
        nearest = np.abs(across[:, None] - centers[None, :]).argmin(axis=1)
        centers = np.array([across[nearest == index].mean() if (nearest == index).any() else centers[index]
                            for index in range(plants)])
    result = []
    for index in range(plants):
        faces = mesh.faces[nearest[labels] == index]
        if not len(faces):
            continue
        used, local = np.unique(faces, return_inverse=True)
        position = mesh.position[used]
        foot = position[position[:, 2] < position[:, 2].min() + 0.02][:, :2].mean(axis=0)
        result.append(Mesh(position - [foot[0], foot[1], position[:, 2].min()], mesh.normal[used], mesh.uv[used],
                           mesh.extra[used], mesh.sway[used], local.reshape(-1, 3)))
    return result


def radial(rng, plants: list, count: int, radius: float, scale: tuple, tilt: float) -> Mesh:
    whole = Mesh.empty()
    for index in range(count):
        angle = index * 2.39996 + rng.uniform(-0.3, 0.3)
        out = np.sqrt((index + 0.5) / count)
        move = (np.cos(angle) * out * radius, np.sin(angle) * out * radius, 0.0)
        plant = plants[rng.integers(len(plants))]
        lean = -out * tilt + rng.uniform(-0.1, 0.1)
        whole += plant.placed(move, angle - np.pi / 2, rng.uniform(*scale) * (1.15 - 0.35 * out), lean)
    return whole


def shell(rng, radius: float, height: float) -> np.ndarray:
    angle = rng.uniform(0, 2 * np.pi)
    up = rng.uniform(0.15, 1.0)
    ring = np.sqrt(1 - (up * 0.9) ** 2)
    reach = radius * ring * rng.uniform(0.75, 1.05)
    return np.array([np.cos(angle) * reach, np.sin(angle) * reach, height * (0.25 + 0.75 * up)])


def flowers(rng, level: int, count: int, radius: float, height: float, size: float, tint: int) -> Mesh:
    whole = Mesh.empty()
    for _ in range(max(1, round(count * (1.0, 0.45, 0.14)[level]))):
        place = shell(rng, radius, height)
        heading = np.arctan2(place[1], place[0]) + rng.uniform(-0.8, 0.8)
        grown = size * (1.0, 1.4, 2.4)[level]
        whole += card(PERIWINKLE, PERIWINKLE_FLOWER, place, heading, rng.uniform(0.1, 1.0), grown, grown,
                      0.5, 2, BLOOM, tint, 0.45)
    return whole


def mound(rng, level: int, count: int, radius: float, height: float, leaf: float) -> Mesh:
    whole = Mesh.empty()
    kept = max(1, round(count * (1.0, 0.3, 0.08)[level]))
    grown = leaf * (1.0, 1.75, 3.3)[level]
    lobes = [np.array(around(rng, radius * 0.75)) + [0, 0, height * rng.uniform(0.3, 0.72)] for _ in range(7)]
    lobes.append(np.array([0.0, 0.0, height * 0.5]))
    for index in range(kept):
        center = lobes[index % len(lobes)]
        out = rng.normal(0, 1, 3)
        out /= np.linalg.norm(out) + 1e-9
        out[2] = abs(out[2]) if rng.uniform() < 0.8 else out[2]
        reach = radius * 0.5 * rng.uniform(0.6, 1.08)
        place = center + out * reach * [1, 1, height / radius * 0.55]
        place[2] = max(place[2], 0.04)
        heading = np.arctan2(out[1], out[0]) + rng.uniform(-1.2, 1.2)
        long = grown * rng.uniform(0.7, 1.3)
        whole += card(PERIWINKLE, PERIWINKLE_LEAF, place, heading, rng.uniform(-0.5, 1.1), long, long * 0.62,
                      0.4, 1, LEAF, 0, 0.2)
    for lobe in lobes:
        whole += stem([np.zeros(3), lobe * [0.45, 0.45, 0.5], lobe], 0.014 * (1.0, 1.4, 2.0)[level], WOOD,
                      2 if level == 0 else 1)
    return whole


def shrub_level(sources, rng, variant: int, level: int) -> Mesh:
    mesh = mound(rng, level, 1550, 0.5 + 0.07 * variant, 0.72 + 0.18 * variant, 0.062)
    plants = stems(sources, "shrub_04", "shrub_04", 4, 1500)
    return mesh + radial(rng, plants, (3, 2, 1)[level], 0.45, (1.3, 1.9 + variant * 0.3), 0.9)


def twig_shrub_level(sources, rng, variant: int, level: int) -> Mesh:
    names = sources["shrub_02"].names()
    mesh = sources["shrub_02"].mesh(names[variant % len(names)]).placed(scale=0.8)
    return mesh + sources["shrub_02"].mesh(names[(variant + 1) % len(names)]).placed(scale=0.6, turn=2.2)


def white_bush_level(sources, rng, variant: int, level: int) -> Mesh:
    plants = stems(sources, "shrub_01", "shrub_01_a", 5, 900)
    return radial(rng, plants, (16, 11, 7)[level], 0.4, (1.0, 1.5 + variant * 0.2), 0.6)


def hibiscus_level(sources, rng, variant: int, level: int) -> Mesh:
    plants = stems(sources, "shrub_01", "shrub_01_a", 5, 900)[2:4]
    mesh = radial(rng, plants, (13, 10, 7)[level], 0.5, (2.8, 3.6 + variant * 0.3), 0.55)
    top = mesh.position[:, 2].max()
    return mesh + flowers(rng, level, 30, 0.7, top * 0.95, 0.075, RED)


def bougainvillea_level(sources, rng, variant: int, level: int) -> Mesh:
    plants = stems(sources, "shrub_04", "shrub_04", 4, 1500)
    mesh = radial(rng, plants, (13, 10, 7)[level], 0.7, (5.0, 6.5 + variant), 0.9)
    top = mesh.position[:, 2].max()
    for _ in range(int((26, 14, 6)[level])):
        place = shell(rng, 0.95, top)
        for _ in range((12, 6, 3)[level]):
            near = place + rng.normal(0, 0.07, 3)
            grown = (0.065, 0.09, 0.16)[level]
            mesh += card(PERIWINKLE, PERIWINKLE_FLOWER, near, rng.uniform(0, 6.3), rng.uniform(-0.3, 1.2),
                         grown, grown, 0.3, 1, BLOOM, MAGENTA, 0.25)
    return mesh


def dry_bush_level(sources, rng, variant: int, level: int) -> Mesh:
    name = f"wild_rooibos_bush_{'abc'[variant]}"
    return sources["wild_rooibos_bush"].mesh(name).placed(scale=(1.5, 1.8, 2.0)[variant])


def fern_level(sources, rng, variant: int, level: int) -> Mesh:
    names = sources["fern_02"].names()
    mesh = sources["fern_02"].mesh(names[variant % 4]).placed(scale=1.3)
    return mesh + sources["fern_02"].mesh(names[(variant + 1) % 4]).placed((0.1, 0.05, 0), 2.0, 0.9)


def big_leaves(rng, level: int, layer: int, rectangle, count: int, stalk: tuple, length: tuple, ratio: float,
               pitch: tuple, bend: float) -> Mesh:
    whole = Mesh.empty()
    for index in range(count):
        heading = index * 2.39996 + rng.uniform(-0.4, 0.4)
        out = np.array([np.cos(heading), np.sin(heading), 0])
        tall = rng.uniform(*stalk)
        top = out * tall * 0.35 + [0, 0, tall]
        whole += stem([out * 0.03, out * tall * 0.1 + [0, 0, tall * 0.6], top], 0.012, 0, 2 if level == 0 else 1)
        long = rng.uniform(*length)
        whole += card(layer, rectangle, top, heading, rng.uniform(*pitch), long, long * ratio, bend,
                      (5, 3, 1)[level], LEAF, 0, 0.14)
    return whole


def taro_level(sources, rng, variant: int, level: int) -> Mesh:
    mesh = big_leaves(rng, level, CALATHEA, CALATHEA_LEAF, 9 + variant * 2, (0.25, 0.8), (0.3, 0.55), 0.82,
                      (-0.5, 0.35), 0.5)
    if level == 0:
        mesh += sources["weed_plant_02"].mesh("weed_plant_02_a_LOD0").placed(scale=2.2, turn=rng.uniform(0, 6))
    return mesh


def heliconia_level(sources, rng, variant: int, level: int) -> Mesh:
    return big_leaves(rng, level, ANTHURIUM, ANTHURIUM_LONG, 13 + variant * 2, (0.3, 1.0), (0.45, 0.8), 0.3,
                      (0.5, 1.35), 0.9)


def banana_level(sources, rng, variant: int, level: int) -> Mesh:
    mesh = Mesh.empty()
    for plant in range(3):
        foot = np.array([0.0, 0.0, 0.0]) if plant == 0 else np.array(around(rng, 0.8))
        tall = rng.uniform(1.6, 2.5) if plant == 0 else rng.uniform(0.8, 1.6)
        top = foot + [rng.uniform(-0.1, 0.1), rng.uniform(-0.1, 0.1), tall]
        mesh += stem([foot, (foot + top) / 2, top], 0.075 * (tall / 2.0), 0, (6, 3, 2)[level])
        leaves = 10 - plant * 2
        for index in range(leaves):
            share = index / leaves
            heading = index * 2.39996 + rng.uniform(-0.3, 0.3)
            long = rng.uniform(1.25, 1.85) * (0.6 + 0.4 * min(tall / 2.0, 1))
            pitch = 1.45 - share * 1.0
            out = np.array([np.cos(heading), np.sin(heading), 0])
            root = top + out * 0.18 + [0, 0, 0.1 - share * 0.3]
            mesh += stem([top - [0, 0, 0.3], root], 0.02, 0, 1)
            mesh += card(ANTHURIUM, ANTHURIUM_LONG, root, heading, pitch, long, long * 0.34,
                         0.7 + share * 1.1, (7, 4, 2)[level], LEAF, 0, 0.16)
    return mesh


def periwinkle_level(sources, rng, variant: int, level: int) -> Mesh:
    names = sources["periwinkle_plant"].names()
    return clump_of(sources, "periwinkle_plant", names, rng, (6, 4, 3)[level], 0.22, (1.0, 1.4))


def yellow_flower_level(sources, rng, variant: int, level: int) -> Mesh:
    name = ("flower_gazania_a_LOD0", "flower_gazania_b_LOD0", "flower_gazania_d_LOD0")[variant]
    mesh = sources["flower_gazania"].mesh(name)
    return mesh + mesh.placed((0.14, 0.09, 0), 2.1, 0.8)


def creeper_level(sources, rng, variant: int, level: int) -> Mesh:
    mesh = Mesh.empty()
    for runner in range((7, 5, 3)[level]):
        heading = rng.uniform(0, 2 * np.pi)
        place = np.array([0.0, 0.0, 0.03])
        path = [place]
        for step in range((9, 6, 4)[level]):
            heading += rng.uniform(-0.45, 0.45)
            place = place + np.array([np.cos(heading), np.sin(heading), 0]) * (0.1, 0.15, 0.22)[level]
            path.append(place)
            size = rng.uniform(0.07, 0.11) * (1.0, 1.4, 2.4)[level]
            mesh += card(PERIWINKLE, PERIWINKLE_LEAF, place + [0, 0, rng.uniform(0, 0.04)],
                         heading + rng.choice((-1.4, 1.4)), rng.uniform(0.1, 0.6), size * 1.3, size, 0.3,
                         2 if level == 0 else 1)
        if level == 0:
            mesh += stem(path, 0.005, 0, 1)
    return mesh


def litter_level(sources, rng, variant: int, level: int) -> Mesh:
    mesh = Mesh.empty()
    leaves = [(PERIWINKLE, PERIWINKLE_LEAF), (PERIWINKLE, PERIWINKLE_YELLOW), (ANTHURIUM, ANTHURIUM_LONG)]
    for _ in range((34, 12, 4)[level]):
        layer, rectangle = leaves[rng.integers(3)]
        place = np.array(around(rng, 0.55)) + [0, 0, rng.uniform(0.006, 0.035)]
        long = rng.uniform(0.07, 0.14) * (1.0, 1.5, 2.4)[level]
        mesh += card(layer, rectangle, place, rng.uniform(0, 6.3), rng.uniform(-0.15, 0.25), long, long * 0.5,
                     rng.uniform(-0.3, 0.4), 1, SOLID, 5, 0.1)
    return mesh


def herb_level(sources, rng, variant: int, level: int) -> Mesh:
    mesh = sources["weed_plant_02"].mesh(f"weed_plant_02_{'abc'[variant]}_LOD0").placed(scale=1.2)
    return mesh + blades(rng, level, 8, 0.12, (0.1, 0.22), 0.007, (0.5, 1.4), (0.2, 0.8))


GRASS_BUDGETS = ((620, 30), (150, 8), (36, 4))
SHRUB_BUDGETS = ((4800, 8), (1100, 4), (220, 2))
SMALL_BUDGETS = ((1800, 24), (420, 6), (80, 2))

KINDS = [
    Kind("meadow", meadow_level, budgets=GRASS_BUDGETS),
    Kind("dry_grass", dry_level, budgets=GRASS_BUDGETS),
    Kind("tuft", tuft_level, budgets=((720, 30), (170, 10), (30, 4)), stiffness=0.7),
    Kind("lawn", lawn_level, variants=2, budgets=((560, 40), (170, 10), (32, 4)), stiffness=0.15),
    Kind("reeds", reeds_level, variants=2, budgets=((900, 40), (240, 12), (70, 6))),
    Kind("shrub", shrub_level, budgets=((6400, 6), (1600, 4), (300, 2)), widening=(1.7, 2.6, 4.0), stiffness=0.25),
    Kind("twig_shrub", twig_shrub_level, budgets=SHRUB_BUDGETS, widening=(1.7, 2.6, 4.0), stiffness=0.35),
    Kind("white_bush", white_bush_level, variants=2, budgets=SHRUB_BUDGETS, stiffness=0.35),
    Kind("hibiscus", hibiscus_level, variants=2, budgets=((6200, 16), (1500, 5), (300, 2)), stiffness=0.25),
    Kind("bougainvillea", bougainvillea_level, variants=2, budgets=((6500, 12), (1600, 5), (320, 3)), stiffness=0.25),
    Kind("dry_bush", dry_bush_level, budgets=SHRUB_BUDGETS, widening=(1.8, 2.8, 4.0), stiffness=0.35),
    Kind("fern", fern_level, budgets=SMALL_BUDGETS, stiffness=0.4),
    Kind("taro", taro_level, variants=2, budgets=SMALL_BUDGETS, widening=(1.2, 1.5, 2.0), stiffness=0.3),
    Kind("heliconia", heliconia_level, variants=2, budgets=SMALL_BUDGETS, widening=(1.2, 1.5, 2.0), stiffness=0.3),
    Kind("banana", banana_level, variants=2, budgets=((2600, 80), (900, 30), (300, 10)), widening=(1.0, 1.1, 1.3),
         stiffness=0.3),
    Kind("periwinkle", periwinkle_level, variants=2, budgets=((2400, 14), (500, 4), (90, 2)), stiffness=0.5),
    Kind("yellow_flower", yellow_flower_level, budgets=((1400, 40), (300, 6), (60, 2)), stiffness=0.4),
    Kind("creeper", creeper_level, variants=2, budgets=((900, 20), (260, 4), (60, 2)), stiffness=0.0),
    Kind("litter", litter_level, variants=2, budgets=((300, 8), (100, 4), (24, 2)), stiffness=0.0),
    Kind("herb", herb_level, budgets=((900, 30), (220, 6), (40, 2)), stiffness=0.4),
]
