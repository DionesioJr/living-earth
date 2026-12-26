import math

import numpy as np
from scipy import sparse
from scipy.sparse.csgraph import connected_components
from scipy.sparse.linalg import splu

from profile_network import Network
from profile_rules import CLEARANCE_M

DATA_SPACING_M = 8.0
BRIDGE_FIDELITY = 0.03
BRIDGE_TARGET_WEIGHT = 0.3
DECK_WEIGHT = 8.0
COUPLING_WEIGHT = 8.0
GRADE_WEIGHT = 8.0
GRADE_TARGET_SHARE = 0.96
CLEARANCE_WEIGHT = 6.0
ROUNDS = 4
SNAP_PASSES = 600
SNAP_RELAXATION = 0.8
HIGHEST_ORDER = 20.0
LEAST_MOBILITY = 0.15
SEPARATE_LEVELS_M = 1.5
CROWN_FADE_M = 10.0
BLOCK_M = 1500.0
HALO_M = 500.0


class Rows:
    def __init__(self, count: int):
        self.count = count
        self.columns, self.values, self.targets = [], [], []

    def add(self, columns: np.ndarray, values: np.ndarray, target: np.ndarray) -> None:
        if len(target):
            self.columns.append(columns)
            self.values.append(values)
            self.targets.append(target)

    def matrix(self) -> tuple[sparse.csr_matrix, np.ndarray]:
        rows, columns, values, start = [], [], [], 0
        for found, value in zip(self.columns, self.values):
            rows.append(np.repeat(np.arange(start, start + len(found)), found.shape[1]))
            columns.append(found.ravel())
            values.append(value.ravel())
            start += len(found)
        shape = (start, self.count)
        matrix = sparse.csr_matrix((np.concatenate(values), (np.concatenate(rows), np.concatenate(columns))), shape)
        return matrix, np.concatenate(self.targets)


def solve_symmetric(normal: sparse.spmatrix, target: np.ndarray, x: np.ndarray, y: np.ndarray, start: np.ndarray) -> np.ndarray:
    normal = normal.tocsr()
    solved = start.copy()
    options = {"SymmetricMode": True}
    column = np.floor((x - x.min()) / BLOCK_M).astype(np.int64)
    row = np.floor((y - y.min()) / BLOCK_M).astype(np.int64)
    key = column * (row.max() + 1) + row
    order = np.argsort(x, kind="stable")
    sorted_x = x[order]
    grouped = np.argsort(key, kind="stable")
    for core in np.split(grouped, np.flatnonzero(np.diff(key[grouped])) + 1):
        west = x.min() + column[core[0]] * BLOCK_M - HALO_M
        south = y.min() + row[core[0]] * BLOCK_M - HALO_M
        strip = order[np.searchsorted(sorted_x, west) : np.searchsorted(sorted_x, west + BLOCK_M + 2 * HALO_M)]
        around = strip[(y[strip] >= south) & (y[strip] < south + BLOCK_M + 2 * HALO_M)]
        around.sort()
        rows = normal[around]
        inner = rows[:, around]
        fixed = rows @ start - inner @ start[around]
        factor = splu(inner.tocsc(), permc_spec="MMD_AT_PLUS_A", diag_pivot_thresh=0.0, options=options)
        found = factor.solve(target[around] - fixed)
        solved[core] = found[np.searchsorted(around, core)]
    return solved


def node_lengths(network: Network) -> np.ndarray:
    total = np.bincount(network.a, network.length, network.count) + np.bincount(network.b, network.length, network.count)
    return np.clip(total / 2, 0.5, 30.0)


def node_maximum(network: Network, values: np.ndarray, start: float = 0.0) -> np.ndarray:
    found = np.full(network.count, start, np.float64)
    np.maximum.at(found, network.a, values)
    np.maximum.at(found, network.b, values)
    return found


def bridge_only(network: Network) -> np.ndarray:
    grounded = np.zeros(network.count, bool)
    grounded[network.a[~network.bridge]] = True
    grounded[network.b[~network.bridge]] = True
    return ~grounded


def bridge_targets(network: Network, ground: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    a, b = network.a[network.bridge], network.b[network.bridge]
    graph = sparse.csr_matrix((np.ones(len(a)), (a, b)), (network.count, network.count))
    _, label = connected_components(graph, directed=False)
    used = np.unique(np.concatenate([a, b]))
    lofty = bridge_only(network)
    ends: dict[int, list[int]] = {}
    for node in used[~lofty[used]]:
        ends.setdefault(int(label[node]), []).append(int(node))
    nodes, targets = [], []
    for node in used[lofty[used]]:
        anchors = ends.get(int(label[node]))
        if not anchors:
            continue
        distance = np.hypot(network.x[anchors] - network.x[node], network.y[anchors] - network.y[node])
        share = 1 / np.maximum(distance, 1.0)
        level = np.maximum(ground[anchors], 1.0)
        nodes.append(node)
        targets.append(max(float((level * share).sum() / share.sum()), float(ground[node])))
    return np.array(nodes, np.int64), np.array(targets)


def solve(network: Network, ground: np.ndarray, deck_nodes: np.ndarray, deck_heights: np.ndarray, report) -> np.ndarray:
    a, b, length = network.a, network.b, network.length
    weight = np.sqrt(node_lengths(network) / DATA_SPACING_M)
    fidelity = node_maximum(network, network.fidelity)
    lofty = bridge_only(network)
    fidelity = np.where(lofty, BRIDGE_FIDELITY, fidelity)
    budget = node_maximum(network, network.budget)

    first, second = network.through_pairs()
    node, one, other = first[:, 0], first[:, 1], second[:, 1]
    before = np.where(a[one] == node, b[one], a[one])
    after = np.where(a[other] == node, b[other], a[other])
    in_length, out_length = length[one], length[other]
    mean = (in_length + out_length) / 2
    smoothing = np.maximum(network.smoothing[one], network.smoothing[other])
    scale = smoothing**2 * np.sqrt(mean / DATA_SPACING_M) / mean
    bend_columns = np.stack([before, node, after], axis=1)
    bend_values = np.stack([1 / in_length, -1 / in_length - 1 / out_length, 1 / out_length], axis=1)
    emphasis = np.ones(len(node))

    over_node, over_segment, share = network.overlaps()
    coupling_columns = np.stack([over_node, a[over_segment], b[over_segment]], axis=1)
    coupling_values = np.stack([np.ones(len(share)), share - 1, -share], axis=1) * COUPLING_WEIGHT
    target_nodes, targets = bridge_targets(network, ground)
    crossings = network.crossings()
    report(f"{network.count} nós, {len(a)} trechos, {len(node)} curvas, {len(share)} sobreposições, {len(crossings)} viadutos")

    grade_weight = np.zeros(len(a))
    grade_sign = np.zeros(len(a))
    clear_active = np.zeros(len(crossings), bool)
    heights = ground.copy()
    heights[target_nodes] = targets
    report("equações montadas")
    for round_index in range(ROUNDS):
        rows = Rows(network.count)
        own = weight * fidelity
        rows.add(np.arange(network.count)[:, None], own[:, None], own * ground)
        values = bend_values * (scale * emphasis)[:, None]
        rows.add(bend_columns, values, np.zeros(len(node)))
        rows.add(coupling_columns, coupling_values, np.zeros(len(share)))
        rows.add(target_nodes[:, None], np.full((len(targets), 1), BRIDGE_TARGET_WEIGHT), targets * BRIDGE_TARGET_WEIGHT)
        rows.add(deck_nodes[:, None], np.full((len(deck_nodes), 1), DECK_WEIGHT), deck_heights * DECK_WEIGHT)
        steep = np.flatnonzero(grade_weight > 0)
        amount = grade_weight[steep]
        rows.add(
            np.stack([a[steep], b[steep]], axis=1),
            np.stack([-amount, amount], axis=1),
            grade_sign[steep] * GRADE_TARGET_SHARE * network.maximum_grade[steep] * length[steep] * amount,
        )
        if clear_active.any():
            columns, coefficients = [], []
            for upper, lower, t, u in (crossings[i] for i in np.flatnonzero(clear_active)):
                columns.append([a[upper], b[upper], a[lower], b[lower]])
                coefficients.append([1 - t, t, u - 1, -u])
            values = np.array(coefficients) * CLEARANCE_WEIGHT
            rows.add(np.array(columns), values, np.full(len(columns), CLEARANCE_M * CLEARANCE_WEIGHT))
        matrix, target = rows.matrix()
        normal = matrix.T @ matrix + 1e-9 * sparse.identity(network.count)
        heights = solve_symmetric(normal, matrix.T @ target, network.x, network.y, heights)

        grade = (heights[b] - heights[a]) / length
        too_steep = np.abs(grade) > network.maximum_grade * 1.01
        offset = np.abs(heights - ground)
        may_grow = (offset[a] < budget[a]) & (offset[b] < budget[b]) & ~network.bridge | network.bridge
        growing = too_steep & may_grow
        grade_weight = np.where(
            growing, np.maximum(grade_weight * 2, GRADE_WEIGHT * network.smoothing / 25), grade_weight
        )
        grade_sign = np.where(growing, np.sign(grade), grade_sign)
        grade_weight = np.where(may_grow, grade_weight, grade_weight * 0.3)
        change = (heights[after] - heights[node]) / out_length - (heights[node] - heights[before]) / in_length
        limit = np.where(change > 0, network.sag[one], network.crest[one]) * mean
        sharp = np.abs(change) > limit
        emphasis = np.where(sharp & (offset[node] < budget[node]), emphasis * 1.8, emphasis)
        fidelity = np.where((offset > budget) & ~lofty, np.minimum(fidelity * 2.5, 30.0), fidelity)
        for index, (upper, lower, t, u) in enumerate(crossings):
            gap = heights[a[upper]] * (1 - t) + heights[b[upper]] * t
            gap -= heights[a[lower]] * (1 - u) + heights[b[lower]] * u
            clear_active[index] |= gap < CLEARANCE_M - 0.2
        report(
            f"volta {round_index + 1}: rampa acima do máximo em {too_steep.sum()}, "
            f"curva vertical curta em {sharp.sum()}, correção mediana {np.median(offset):.3f} m"
        )
    return snapped(network, heights, over_node, over_segment, share)


def snapped(network: Network, heights: np.ndarray, nodes: np.ndarray, segments: np.ndarray, share: np.ndarray) -> np.ndarray:
    a, b = network.a[segments], network.b[segments]
    apart = np.abs(heights[a] * (1 - share) + heights[b] * share - heights[nodes])
    same_level = apart < SEPARATE_LEVELS_M
    nodes, share, a, b = nodes[same_level], share[same_level], a[same_level], b[same_level]
    order = node_maximum(network, network.order)
    mobility = np.maximum(1.0 - order / HIGHEST_ORDER, LEAST_MOBILITY) ** 2
    weight = np.bincount(nodes, minlength=network.count).astype(np.float64)
    weight += np.bincount(a, 1 - share, network.count) + np.bincount(b, share, network.count)
    scale = mobility / np.maximum(weight, 1.0)
    largest = np.zeros(network.count)
    for end in (nodes, a, b):
        np.maximum.at(largest, end, np.maximum(mobility[nodes], np.maximum(mobility[a], mobility[b])))
    scale /= np.maximum(largest, LEAST_MOBILITY**2)
    heights = heights.copy()
    for _ in range(SNAP_PASSES):
        error = heights[a] * (1 - share) + heights[b] * share - heights[nodes]
        step = -np.bincount(nodes, error, network.count)
        step += np.bincount(a, error * (1 - share), network.count) + np.bincount(b, error * share, network.count)
        heights -= step * scale * SNAP_RELAXATION
    return heights


def junction_grades(network: Network, heights: np.ndarray) -> np.ndarray:
    grades = np.zeros((network.count, 2))
    rank = np.full(network.count, -1)
    a, b, length = network.a, network.b, network.length
    degree = np.bincount(a, minlength=network.count) + np.bincount(b, minlength=network.count)
    first, second = network.through_pairs()
    node, one, other = first[:, 0], first[:, 1], second[:, 1]
    before = np.where(a[one] == node, b[one], a[one])
    after = np.where(a[other] == node, b[other], a[other])
    crossing = degree[node] >= 3
    pair_order = np.maximum(network.order[one], network.order[other])
    for index in np.flatnonzero(crossing)[np.argsort(pair_order[crossing], kind="stable")]:
        here = node[index]
        start, end = before[index], after[index]
        rise = (heights[end] - heights[start]) / (length[one[index]] + length[other[index]])
        across = np.array([network.x[end] - network.x[start], network.y[end] - network.y[start]])
        grades[here] = rise * across / max(float(np.hypot(*across)), 1e-6)
        rank[here] = pair_order[index]
    nodes, segments, _ = network.overlaps()
    own = node_maximum(network, network.order)
    for index in np.argsort(network.order[segments], kind="stable"):
        here, segment = nodes[index], segments[index]
        order = network.order[segment]
        if order < rank[here] or order < own[here]:
            continue
        start, end = a[segment], b[segment]
        across = np.array([network.x[end] - network.x[start], network.y[end] - network.y[start]])
        grades[here] = (heights[end] - heights[start]) * across / max(float(across @ across), 1e-6)
        rank[here] = order
    return grades


def cross_drops(network: Network) -> np.ndarray:
    degree = np.bincount(network.a, minlength=network.count) + np.bincount(network.b, minlength=network.count)
    distance = np.where(degree >= 3, 0.0, math.inf)
    nodes, segments, _ = network.overlaps()
    for found in (nodes, network.a[segments], network.b[segments]):
        distance[found] = 0.0
    for _ in range(int(CROWN_FADE_M / 2) + 1):
        np.minimum.at(distance, network.a, distance[network.b] + network.length)
        np.minimum.at(distance, network.b, distance[network.a] + network.length)
    drop = node_maximum(network, network.fall * network.half)
    return drop * np.clip(distance / CROWN_FADE_M, 0.0, 1.0)
