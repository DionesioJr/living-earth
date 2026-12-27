import argparse
import json
import os
from concurrent.futures import ProcessPoolExecutor

import codec
import overture

GROUPS = ["near", "local", "minor", "mid", "far", "furniture"]


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("output")
    options = arguments.parse_args()
    sizes = {}
    counts = {}
    with ProcessPoolExecutor(8) as pool:
        for group in GROUPS:
            paths = [
                os.path.join(folder, name)
                for folder, _, names in os.walk(os.path.join(options.output, group))
                for name in names
                if name.endswith(".bin")
            ]
            sizes[group] = sum(pool.map(codec.compact, paths, chunksize=64))
            counts[group] = len(paths)
            print(group, counts[group], "files", round(sizes[group] / 1e6), "MB", flush=True)
    metadata = {
        "source": f"Overture Maps Foundation, transportation e base/infrastructure, versão {overture.RELEASE}",
        "attribution": "Estradas do mundo: © colaboradores do OpenStreetMap, Overture Maps Foundation e TomTom (ODbL)",
        "license": "ODbL-1.0",
        "encoding": "zlib-binary",
        "release": overture.RELEASE,
        "bytes": sizes,
        "files": counts,
    }
    with open(os.path.join(options.output, "metadata.json"), "w", encoding="utf-8") as target:
        json.dump(metadata, target, ensure_ascii=False, indent=2)


if __name__ == "__main__":
    main()
