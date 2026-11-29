# SPDX-License-Identifier: GPL-3.0-only
"""Download Prismarine minecraft-data items.json (via dataPaths) and emit gzip tables.

Output per version: one `name<TAB>id` line per item, gzip-compressed.
"""

from __future__ import annotations

import gzip
import json
import os
import urllib.request

# Logical Hollow generations → Prismarine pc/ folder that actually hosts items.json
# (see data/dataPaths.json). 1.16.5 points at 1.16.2, 1.18.2 at 1.18, 1.20.4 at 1.20.3.
VERSIONS = [
    "1.13.2",
    "1.14.4",
    "1.15.2",
    "1.16.1",
    "1.16.2",
    "1.17",
    "1.18",
    "1.19",
    "1.19.3",
    "1.19.4",
    "1.20",
    "1.20.3",
    "1.20.5",
    "1.21.1",
    "1.21.3",
    "1.21.4",
    "1.21.5",
    "1.21.6",
    "1.21.8",
    "1.21.9",
    "1.21.11",
    "26.1",
]

OUT = os.path.join(
    os.path.dirname(__file__),
    "..",
    "crates",
    "hollow-world",
    "resources",
    "items",
)
BASE = "https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc"


def fetch(ver: str) -> list:
    url = f"{BASE}/{ver}/items.json"
    print("fetch", url)
    with urllib.request.urlopen(url, timeout=60) as r:
        return json.loads(r.read().decode("utf-8"))


def emit(items: list) -> bytes:
    lines = []
    for it in items:
        name = it.get("name")
        if not name:
            continue
        lines.append(f"{name}\t{int(it.get('id', 0))}")
    return ("\n".join(lines) + "\n").encode("utf-8")


def main() -> None:
    os.makedirs(OUT, exist_ok=True)
    for ver in VERSIONS:
        try:
            items = fetch(ver)
        except Exception as e:
            print("skip", ver, e)
            continue
        path = os.path.join(OUT, f"{ver}.txt.gz")
        with gzip.open(path, "wb", compresslevel=9) as f:
            f.write(emit(items))
        print("wrote", path, "items", len(items))


if __name__ == "__main__":
    main()
