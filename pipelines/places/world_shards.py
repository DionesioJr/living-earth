import json
import shutil
import zlib
from collections import defaultdict
from pathlib import Path

SHORTEST_PREFIX = 3
DEEPEST_PREFIX = 8
MOST_PER_SHARD = 5_000
PACK = "shards.bin"

Entry = tuple[list[str], str]


def prefix_of(key: str, depth: int) -> str:
    return (key + " " * (SHORTEST_PREFIX - len(key)) if len(key) < SHORTEST_PREFIX else key + " ")[:depth]


def split(entries: list[Entry], depth: int, parent: str | None) -> dict[str, list[str]]:
    groups = defaultdict(dict)
    for keys, line in entries:
        for key in keys:
            prefix = prefix_of(key, depth)
            if parent is None or prefix.startswith(parent):
                groups[prefix][line] = keys
    shards = {}
    for prefix, found in groups.items():
        if len(found) > MOST_PER_SHARD and depth < DEEPEST_PREFIX and len(prefix) == depth:
            shards |= split([(keys, line) for line, keys in found.items()], depth + 1, prefix)
        else:
            shards[prefix] = list(found)
    return shards


def publish_shards(entries: list[Entry], output: Path) -> tuple[int, int]:
    shutil.rmtree(output, ignore_errors=True)
    output.mkdir(parents=True)
    spans = {}
    size = 0
    with (output / PACK).open("wb") as pack:
        for prefix, lines in sorted(split(entries, SHORTEST_PREFIX, None).items()):
            compressed = zlib.compress(("\n".join(lines) + "\n").encode(), 9)
            pack.write(compressed)
            spans[prefix] = [size, len(compressed)]
            size += len(compressed)
    (output / "metadata.json").write_text(json.dumps({"shards": spans}, ensure_ascii=False), encoding="utf-8")
    return len(spans), size
