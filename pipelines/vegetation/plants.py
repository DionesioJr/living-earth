# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "pillow>=11"]
# ///
import argparse
import json
import zlib
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

from plant_kinds import KINDS
from plant_layers import GENERATED, PAINTERS
from plant_meshes import Mesh, Source, shaded, thinned

LAYERS = (
    "grass_medium_01",
    "grass_medium_02",
    "grass_bermuda_01",
    "shrub_01",
    "shrub_02",
    "shrub_04",
    "fern_02",
    "weed_plant_02",
    "anthurium_botany_01",
    "calathea_orbifolia_01",
    "periwinkle_plant",
    "flower_gazania",
    "wild_rooibos_bush",
    "dandelion_01",
)
SIZE = 1024
OUTPUT = Path(__file__).resolve().parents[2] / "assets" / "vegetation"


def texture(folder: Path) -> Image.Image:
    color = Image.open(next((folder / "textures").glob("*diff*"))).convert("RGB").resize((SIZE, SIZE), Image.LANCZOS)
    alpha_file = next((path for path in folder.iterdir() if path.name.lower().startswith("alpha.")), None)
    if alpha_file:
        alpha = Image.open(alpha_file).convert("L").resize((SIZE, SIZE), Image.LANCZOS)
    else:
        alpha = Image.new("L", (SIZE, SIZE), 255)
    opaque = np.asarray(alpha) > 127
    pixels = np.asarray(color).astype(np.float32)
    known = np.where(opaque[..., None], pixels, 0)
    weight = opaque.astype(np.float32)
    filled = pixels.copy()
    missing = ~opaque
    for radius in (2, 6, 18, 54):
        blurred = [
            np.asarray(Image.fromarray(channel.astype(np.uint8)).filter(ImageFilter.BoxBlur(radius)), np.float32)
            for channel in (known[..., 0], known[..., 1], known[..., 2], weight * 255)
        ]
        reached = missing & (blurred[3] > 4)
        for channel in range(3):
            filled[..., channel][reached] = np.clip(blurred[channel][reached] * 255 / blurred[3][reached], 0, 255)
        missing &= ~reached
    filled[missing] = pixels[opaque].mean(axis=0)
    result = Image.fromarray(filled.astype(np.uint8)).convert("RGBA")
    result.putalpha(alpha)
    return result


def packed(mesh: Mesh) -> np.ndarray:
    layout = np.dtype([("position", "<f4", 3), ("normal", "i1", 4), ("uv", "<u2", 2), ("extra", "u1", 4)])
    vertices = np.zeros(len(mesh.position), layout)
    vertices["position"] = mesh.position
    length = np.linalg.norm(mesh.normal, axis=1, keepdims=True)
    vertices["normal"][:, :3] = np.round(mesh.normal / np.maximum(length, 1e-9) * 127)
    vertices["normal"][:, 3] = np.round(np.clip(mesh.sway, 0, 1) * 127)
    vertices["uv"] = np.round(np.clip(mesh.uv, 0, 1) * 65535)
    vertices["extra"] = np.round(mesh.extra)
    return vertices


def build(raw: Path) -> None:
    sources = {name: Source(raw / name, layer) for layer, name in enumerate(LAYERS)}
    vertices, indices, kinds = [], [], []
    vertex_count = index_count = 0
    for kind in KINDS:
        variants = []
        for variant in range(kind.variants):
            details = []
            height = radius = 0.0
            for level, (budget, per_part) in enumerate(kind.budgets):
                rng = np.random.default_rng(1000 + variant * 97 + len(kinds))
                whole = shaded(kind.build(sources, rng, variant, level), kind.stiffness)
                if level == 0:
                    height = float(whole.position[:, 2].max())
                    radius = float(np.linalg.norm(whole.position[:, :2], axis=1).max())
                mesh = thinned(whole, budget, per_part, variant + level * 31, kind.widening[level])
                vertices.append(packed(mesh))
                indices.append((mesh.faces + vertex_count).astype("<u4").reshape(-1))
                details.append([index_count, int(mesh.faces.size)])
                vertex_count += len(mesh.position)
                index_count += int(mesh.faces.size)
            variants.append({
                "height_m": round(height, 3),
                "radius_m": round(radius, 3),
                "lods": details,
            })
        kinds.append({"name": kind.name, "variants": variants})
        print(kind.name, [[detail[1] // 3 for detail in item["lods"]] for item in variants], flush=True)
    OUTPUT.mkdir(parents=True, exist_ok=True)
    content = b"".join(part.tobytes() for part in vertices) + b"".join(part.tobytes() for part in indices)
    (OUTPUT / "plants.bin").write_bytes(zlib.compress(content, 9))
    manifest = {"vertices": vertex_count, "indices": index_count, "layers": len(LAYERS) + len(GENERATED), "kinds": kinds}
    (OUTPUT / "plants.json").write_text(json.dumps(manifest, separators=(",", ":")) + "\n")
    textures = {name: texture(raw / name) for name in LAYERS}
    textures.update({name: PAINTERS[name](textures) for name in GENERATED})
    sheet = Image.new("RGBA", (SIZE, SIZE * len(textures)))
    for layer, image in enumerate(textures.values()):
        sheet.paste(image, (0, layer * SIZE))
    sheet.save(OUTPUT / "plants_color.png", optimize=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="Monta os modelos e texturas das plantas do chão.")
    parser.add_argument("raw", type=Path, help="pasta criada por plants_download.py")
    build(parser.parse_args().raw.resolve())


if __name__ == "__main__":
    main()
