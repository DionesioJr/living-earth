import json
from dataclasses import dataclass
from pathlib import Path

import numpy as np

LEAF = 0
BLADE = 1
SOLID = 2
BLOOM = 3


@dataclass
class Mesh:
    position: np.ndarray
    normal: np.ndarray
    uv: np.ndarray
    extra: np.ndarray
    sway: np.ndarray
    faces: np.ndarray

    @staticmethod
    def empty() -> "Mesh":
        return Mesh(
            np.zeros((0, 3)), np.zeros((0, 3)), np.zeros((0, 2)), np.zeros((0, 4)), np.zeros(0),
            np.zeros((0, 3), np.int64),
        )

    def __add__(self, other: "Mesh") -> "Mesh":
        return Mesh(
            np.vstack([self.position, other.position]),
            np.vstack([self.normal, other.normal]),
            np.vstack([self.uv, other.uv]),
            np.vstack([self.extra, other.extra]),
            np.concatenate([self.sway, other.sway]),
            np.vstack([self.faces, other.faces + len(self.position)]),
        )

    def placed(self, move=(0.0, 0.0, 0.0), turn: float = 0.0, scale: float = 1.0, tilt: float = 0.0) -> "Mesh":
        tilted = np.array([[1, 0, 0], [0, np.cos(tilt), -np.sin(tilt)], [0, np.sin(tilt), np.cos(tilt)]])
        turned = np.array([[np.cos(turn), -np.sin(turn), 0], [np.sin(turn), np.cos(turn), 0], [0, 0, 1]])
        matrix = turned @ tilted
        return Mesh(
            self.position @ matrix.T * scale + np.array(move),
            self.normal @ matrix.T,
            self.uv,
            self.extra,
            self.sway,
            self.faces,
        )


def rotation_of(quaternion) -> np.ndarray:
    x, y, z, w = quaternion
    return np.array([
        [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
        [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
        [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
    ])


class Source:
    def __init__(self, folder: Path, layer: int):
        self.layer = layer
        self.folder = folder
        self.document = json.loads(next(folder.glob("*.gltf")).read_text())
        self.buffers = [(folder / item["uri"]).read_bytes() for item in self.document["buffers"]]

    def accessor(self, index: int) -> np.ndarray:
        accessor = self.document["accessors"][index]
        view = self.document["bufferViews"][accessor["bufferView"]]
        kind = {5121: np.uint8, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}[accessor["componentType"]]
        width = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[accessor["type"]]
        start = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
        size = kind().itemsize * width
        stride = view.get("byteStride", size)
        raw = np.frombuffer(self.buffers[view["buffer"]], np.uint8, stride * (accessor["count"] - 1) + size, start)
        rows = np.lib.stride_tricks.sliding_window_view(raw, size)[::stride]
        return np.frombuffer(rows.tobytes(), kind).reshape(accessor["count"], width)

    def names(self) -> list[str]:
        return [node["name"] for node in self.document["nodes"] if "mesh" in node]

    def mesh(self, name: str) -> Mesh:
        node = next(node for node in self.document["nodes"] if node["name"] == name)
        rotation = rotation_of(node.get("rotation", (0, 0, 0, 1)))
        matrix = rotation * np.array(node.get("scale", (1, 1, 1)))
        upright = np.array([[1, 0, 0], [0, 0, -1], [0, 1, 0]])
        whole = Mesh.empty()
        for part in self.document["meshes"][node["mesh"]]["primitives"]:
            position = self.accessor(part["attributes"]["POSITION"]) @ matrix.T @ upright.T
            normal = self.accessor(part["attributes"]["NORMAL"]) @ rotation.T @ upright.T
            uv = self.accessor(part["attributes"]["TEXCOORD_0"]).astype(float)
            faces = self.accessor(part["indices"]).reshape(-1, 3).astype(np.int64)
            material = part.get("material", 0)
            extra = np.tile([self.layer, 255, LEAF, 0], (len(position), 1))
            if len(self.document["materials"]) > 1:
                extra[:, 2] = SOLID if material == 2 else LEAF
                extra[:, 3] = 1 if material == 2 else 0
            whole += Mesh(position, normal, uv, extra, np.zeros(len(position)), faces)
        whole.position = whole.position - np.array([0, 0, whole.position[:, 2].min()])
        return whole


def components(mesh: Mesh) -> np.ndarray:
    _, welded = np.unique(np.round(mesh.position, 5), axis=0, return_inverse=True)
    welded = welded.reshape(-1)
    parent = np.arange(welded.max() + 1)

    def root(item: int) -> int:
        while parent[item] != item:
            parent[item] = parent[parent[item]]
            item = parent[item]
        return item

    for a, b, c in welded[mesh.faces]:
        first = root(a)
        parent[root(b)] = first
        parent[root(c)] = first
    labels = np.array([root(welded[face[0]]) for face in mesh.faces])
    return np.unique(labels, return_inverse=True)[1].reshape(-1)


def clustered(mesh: Mesh, faces: np.ndarray, most: int) -> Mesh:
    used, local = np.unique(faces, return_inverse=True)
    local = local.reshape(faces.shape)
    position = mesh.position[used]
    extent = np.ptp(position, axis=0).max() + 1e-6
    cells = 40.0
    chosen = local
    group = np.arange(len(used))
    while len(chosen) > most and cells > 0.6:
        keys = np.floor((position - position.min(axis=0)) / (extent / cells)).astype(np.int64)
        uv_keys = np.floor(mesh.uv[used] * 4).astype(np.int64)
        _, group = np.unique(np.hstack([keys, uv_keys]), axis=0, return_inverse=True)
        group = group.reshape(-1)
        moved = group[local]
        keep = (moved[:, 0] != moved[:, 1]) & (moved[:, 1] != moved[:, 2]) & (moved[:, 0] != moved[:, 2])
        chosen = moved[keep]
        cells *= 0.7
    if len(chosen) == len(local):
        group = np.arange(len(used))
        chosen = local
    count = group.max() + 1
    weight = np.maximum(np.bincount(group, minlength=count), 1)[:, None]

    def mean(values: np.ndarray) -> np.ndarray:
        total = np.zeros((count, values.shape[1]))
        np.add.at(total, group, values)
        return total / weight

    first = np.zeros(count, np.int64)
    first[group] = used
    normal = mean(mesh.normal[used])
    normal /= np.linalg.norm(normal, axis=1, keepdims=True) + 1e-9
    live, renumbered = np.unique(chosen, return_inverse=True)
    return Mesh(
        mean(position)[live],
        normal[live],
        mean(mesh.uv[used])[live],
        mesh.extra[first][live],
        mean(mesh.sway[used][:, None])[live, 0],
        renumbered.reshape(chosen.shape),
    )


def widened(mesh: Mesh, factor: float) -> Mesh:
    center = mesh.position.mean(axis=0)
    offset = mesh.position - center
    if len(offset) < 3 or factor <= 1.0:
        return mesh
    _, _, axes = np.linalg.svd(offset, full_matrices=False)
    along = offset @ axes.T
    along[:, 0] *= factor ** 0.3
    along[:, 1:] *= factor
    mesh.position = center + along @ axes
    mesh.position[:, 2] = np.maximum(mesh.position[:, 2], 0)
    return mesh


def thinned(mesh: Mesh, budget: int, per_part: int, seed: int, most_widening: float = 2.5) -> Mesh:
    if len(mesh.faces) <= budget:
        return mesh
    labels = components(mesh)
    order = np.random.default_rng(seed).permutation(labels.max() + 1)
    pieces = []
    spent = 0
    sizes = areas(mesh)
    total_area = sizes.sum()
    kept_area = 0.0
    grouped = np.split(np.argsort(labels, kind="stable"), np.cumsum(np.bincount(labels))[:-1])
    for label in order:
        chosen = grouped[label]
        if spent >= budget:
            break
        piece = clustered(mesh, mesh.faces[chosen], per_part)
        if not len(piece.faces):
            piece = clustered(mesh, mesh.faces[chosen], len(chosen))
        if pieces and spent + len(piece.faces) > budget:
            continue
        spent += len(piece.faces)
        kept_area += sizes[chosen].sum()
        pieces.append(piece)
    factor = min(np.sqrt(total_area / max(kept_area, 1e-9)), most_widening)
    return joined([widened(piece, factor) for piece in pieces])


def joined(pieces: list) -> Mesh:
    if not pieces:
        return Mesh.empty()
    offsets = np.cumsum([0] + [len(piece.position) for piece in pieces[:-1]])
    return Mesh(
        np.vstack([piece.position for piece in pieces]),
        np.vstack([piece.normal for piece in pieces]),
        np.vstack([piece.uv for piece in pieces]),
        np.vstack([piece.extra for piece in pieces]),
        np.concatenate([piece.sway for piece in pieces]),
        np.vstack([piece.faces + offset for piece, offset in zip(pieces, offsets)]),
    )


def areas(mesh: Mesh) -> np.ndarray:
    a, b, c = (mesh.position[mesh.faces[:, corner]] for corner in range(3))
    return np.linalg.norm(np.cross(b - a, c - a), axis=1) / 2


def strip(points: np.ndarray, sides: np.ndarray, uv: np.ndarray, extra, normals: np.ndarray) -> Mesh:
    rows = len(points)
    position = np.empty((rows * 2, 3))
    position[0::2] = points - sides
    position[1::2] = points + sides
    faces = []
    for row in range(rows - 1):
        a = row * 2
        faces += [(a, a + 1, a + 3), (a, a + 3, a + 2)]
    return Mesh(
        position,
        np.repeat(normals, 2, axis=0),
        uv,
        np.tile(extra, (rows * 2, 1)).astype(float),
        np.zeros(rows * 2),
        np.array(faces, np.int64),
    )


def blade(root, heading: float, length: float, lean: float, droop: float, width: float,
          segments: int, tone: int = 0) -> Mesh:
    steps = np.linspace(0, 1, segments + 1)
    out = np.array([np.cos(heading), np.sin(heading), 0])
    across = np.array([-np.sin(heading), np.cos(heading), 0])
    angle = lean + droop * steps ** 1.6
    piece = length / segments
    points = [np.array(root, float)]
    for step in range(segments):
        middle = (angle[step] + angle[step + 1]) / 2
        points.append(points[-1] + (out * np.sin(middle) + np.array([0, 0, np.cos(middle)])) * piece)
    points = np.array(points)
    widths = width * (1 - steps ** 2.6) * (0.6 + 0.4 * np.minimum(steps * 4, 1)) + width * 0.32
    sides = across[None, :] * (widths[:, None] / 2)
    normals = -out[None, :] * np.cos(angle)[:, None] + np.array([0, 0, 1]) * np.sin(angle)[:, None]
    normals = normals + np.array([0, 0, 0.35])
    normals /= np.linalg.norm(normals, axis=1, keepdims=True)
    uv = np.array([[u, step] for step in steps for u in (0.0, 1.0)])
    return strip(points, sides, uv, [0, 255, BLADE, tone], normals)


def stem(path: list, radius: float, tone: int, sides: int = 3) -> Mesh:
    points = np.array(path, float)
    whole = Mesh.empty()
    for side in range(sides):
        angle = np.pi * side / sides
        across = np.array([np.cos(angle), np.sin(angle), 0]) * radius
        widths = np.linspace(1.0, 0.45, len(points))[:, None]
        normal = np.cross(across, [0, 0, 1])
        normal /= np.linalg.norm(normal) + 1e-9
        uv = np.array([[u, v] for v in np.linspace(0, 1, len(points)) for u in (0.0, 1.0)])
        whole += strip(points, across[None, :] * widths, uv, [0, 255, SOLID, tone], np.tile(normal, (len(points), 1)))
    return whole


def card(layer: int, rectangle, root, heading: float, pitch: float, length: float, width: float,
         bend: float = 0.6, segments: int = 3, material: int = LEAF, tint: int = 0, fold: float = 0.15) -> Mesh:
    left, top, right, bottom = rectangle
    lies = (right - left) > (bottom - top)
    out = np.array([np.cos(heading), np.sin(heading), 0])
    across = np.array([-np.sin(heading), np.cos(heading), 0])
    points = [np.array(root, float)]
    normals = []
    for step in range(segments + 1):
        angle = pitch - bend * step / segments
        direction = out * np.cos(angle) + np.array([0, 0, np.sin(angle)])
        normal = -out * np.sin(angle) + np.array([0, 0, np.cos(angle)])
        normals.append(normal)
        if step:
            points.append(points[-1] + direction * length / segments)
    steps = np.linspace(0, 1, segments + 1)
    rows = []
    for step, point, normal in zip(steps, points, normals):
        for side, across_share in ((-1, 0.0), (0, 0.5), (1, 1.0)):
            position = point + across * side * width / 2 + normal * fold * width * abs(side)
            if lies:
                uv = (left + (right - left) * step, top + (bottom - top) * across_share)
            else:
                uv = (left + (right - left) * across_share, bottom - (bottom - top) * step)
            tipped = normal - across * side * fold
            rows.append((position, tipped / np.linalg.norm(tipped), uv))
    faces = []
    for step in range(segments):
        for side in range(2):
            a = step * 3 + side
            faces += [(a, a + 1, a + 4), (a, a + 4, a + 3)]
    count = len(rows)
    return Mesh(
        np.array([row[0] for row in rows]),
        np.array([row[1] for row in rows]),
        np.array([row[2] for row in rows]),
        np.tile([layer, 255, material, tint], (count, 1)).astype(float),
        np.zeros(count),
        np.array(faces, np.int64),
    )


def shaded(mesh: Mesh, stiffness: float = 1.0) -> Mesh:
    height = max(mesh.position[:, 2].max(), 1e-3)
    share = np.clip(mesh.position[:, 2] / height, 0, 1)
    reach = np.linalg.norm(mesh.position[:, :2], axis=1)
    widest = max(reach.max(), 1e-3)
    inside = 1 - np.clip(reach / widest, 0, 1)
    occlusion = 0.32 + 0.68 * np.clip(share * 1.25 + (1 - inside) * 0.25, 0, 1) ** 0.8
    mesh.extra = mesh.extra.astype(float).copy()
    mesh.extra[:, 1] = np.round(occlusion * 255)
    mesh.sway = share ** 1.6 * stiffness
    return mesh
