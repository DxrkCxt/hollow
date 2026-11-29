# SPDX-License-Identifier: GPL-3.0-only
"""Download Prismarine minecraft-data blocks.json and emit compact tables.

Output (gzip text) per version:
  name<TAB>min<TAB>default<TAB>emit<TAB>filter<TAB>trans<TAB>propcount
  then one line per property: name:kind:n[:v1,v2,...]
"""

from __future__ import annotations

import argparse
import gzip
import json
import os
import urllib.request
from pathlib import Path

DATA_REVISION = "68c9e840e127858e9548b0d477b992202120dfaa"

VERSIONS = [
    "1.13",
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
    "1.20.2",
    "1.20.4",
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
    "blocks",
)


def fetch(ver: str) -> list:
    url = (
        "https://raw.githubusercontent.com/PrismarineJS/minecraft-data/"
        f"{DATA_REVISION}/data/pc/{ver}/blocks.json"
    )
    print("fetch", ver)
    with urllib.request.urlopen(url, timeout=60) as r:
        return json.loads(r.read().decode("utf-8"))


def emit(blocks: list) -> bytes:
    lines: list[str] = []
    for b in blocks:
        name = b["name"]
        props = b.get("states") or []
        trans = 1 if b.get("transparent") else 0
        lines.append(
            "\t".join(
                [
                    name,
                    str(b.get("minStateId", 0)),
                    str(b.get("defaultState", 0)),
                    str(int(b.get("emitLight") or 0)),
                    str(int(b.get("filterLight") or 0)),
                    str(trans),
                    str(len(props)),
                ]
            )
        )
        for p in props:
            kind = p.get("type", "int")
            n = int(p.get("num_values") or 0)
            vals = p.get("values") or []
            extra = ",".join(str(v) for v in vals) if vals else ""
            if extra:
                lines.append(f"{p['name']}:{kind}:{n}:{extra}")
            else:
                lines.append(f"{p['name']}:{kind}:{n}")
    return ("\n".join(lines) + "\n").encode("utf-8")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--json-dir", type=Path, help="Use a directory of already downloaded VERSION.json inputs")
    parser.add_argument("versions", nargs="*", default=VERSIONS)
    args = parser.parse_args()
    os.makedirs(OUT, exist_ok=True)
    for ver in args.versions:
        try:
            blocks = (
                json.loads((args.json_dir / f"{ver}.json").read_text(encoding="utf-8"))
                if args.json_dir
                else fetch(ver)
            )
        except Exception as e:
            if args.json_dir:
                raise
            print("skip", ver, e)
            continue
        path = os.path.join(OUT, f"{ver}.txt.gz")
        Path(path).write_bytes(gzip.compress(emit(blocks), mtime=0))
        print("wrote", path, "blocks", len(blocks))


if __name__ == "__main__":
    main()
