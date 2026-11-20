#!/usr/bin/env python3
"""Rebuild codec_26_2.nbt from an official 26.2 datapack dump.

Keeps the previous codec's per-registry entry order so Update Tags IDs stay
valid, then appends any 26.2-only entries (bounce, sulfur_caves, …) and any
new registries (sulfur_cube_archetype) with real datapack NBT.
"""

from __future__ import annotations

import gzip
import json
import struct
import sys
from pathlib import Path

TAG_END = 0
TAG_BYTE = 1
TAG_SHORT = 2
TAG_INT = 3
TAG_LONG = 4
TAG_FLOAT = 5
TAG_DOUBLE = 6
TAG_BYTE_ARRAY = 7
TAG_STRING = 8
TAG_LIST = 9
TAG_COMPOUND = 10
TAG_INT_ARRAY = 11
TAG_LONG_ARRAY = 12

FOLDER_TO_REGISTRY = {
    "banner_pattern": "minecraft:banner_pattern",
    "cat_sound_variant": "minecraft:cat_sound_variant",
    "cat_variant": "minecraft:cat_variant",
    "chat_type": "minecraft:chat_type",
    "chicken_sound_variant": "minecraft:chicken_sound_variant",
    "chicken_variant": "minecraft:chicken_variant",
    "cow_sound_variant": "minecraft:cow_sound_variant",
    "cow_variant": "minecraft:cow_variant",
    "damage_type": "minecraft:damage_type",
    "dialog": "minecraft:dialog",
    "dimension_type": "minecraft:dimension_type",
    "enchantment": "minecraft:enchantment",
    "frog_variant": "minecraft:frog_variant",
    "instrument": "minecraft:instrument",
    "jukebox_song": "minecraft:jukebox_song",
    "painting_variant": "minecraft:painting_variant",
    "pig_sound_variant": "minecraft:pig_sound_variant",
    "pig_variant": "minecraft:pig_variant",
    "sulfur_cube_archetype": "minecraft:sulfur_cube_archetype",
    "test_environment": "minecraft:test_environment",
    "test_instance": "minecraft:test_instance",
    "timeline": "minecraft:timeline",
    "trim_material": "minecraft:trim_material",
    "trim_pattern": "minecraft:trim_pattern",
    "wolf_sound_variant": "minecraft:wolf_sound_variant",
    "wolf_variant": "minecraft:wolf_variant",
    "world_clock": "minecraft:world_clock",
    "zombie_nautilus_variant": "minecraft:zombie_nautilus_variant",
}


class NbtReader:
    def __init__(self, data: bytes) -> None:
        self.data = data
        self.i = 0

    def remaining(self) -> int:
        return len(self.data) - self.i

    def u8(self) -> int:
        v = self.data[self.i]
        self.i += 1
        return v

    def i8(self) -> int:
        return struct.unpack_from(">b", self.data, self._adv(1))[0]

    def i16(self) -> int:
        return struct.unpack_from(">h", self.data, self._adv(2))[0]

    def i32(self) -> int:
        return struct.unpack_from(">i", self.data, self._adv(4))[0]

    def i64(self) -> int:
        return struct.unpack_from(">q", self.data, self._adv(8))[0]

    def f32(self) -> float:
        return struct.unpack_from(">f", self.data, self._adv(4))[0]

    def f64(self) -> float:
        return struct.unpack_from(">d", self.data, self._adv(8))[0]

    def _adv(self, n: int) -> int:
        start = self.i
        self.i += n
        return start

    def string(self) -> str:
        n = self.i16()
        raw = self.data[self.i : self.i + n]
        self.i += n
        return raw.decode("utf-8")

    def payload(self, tag: int):
        if tag == TAG_BYTE:
            return ("byte", self.i8())
        if tag == TAG_SHORT:
            return ("short", self.i16())
        if tag == TAG_INT:
            return ("int", self.i32())
        if tag == TAG_LONG:
            return ("long", self.i64())
        if tag == TAG_FLOAT:
            return ("float", self.f32())
        if tag == TAG_DOUBLE:
            return ("double", self.f64())
        if tag == TAG_BYTE_ARRAY:
            n = self.i32()
            raw = self.data[self.i : self.i + n]
            self.i += n
            return ("byte_array", raw)
        if tag == TAG_STRING:
            return ("string", self.string())
        if tag == TAG_LIST:
            inner = self.u8()
            n = self.i32()
            return ("list", inner, [self.payload(inner) for _ in range(n)])
        if tag == TAG_COMPOUND:
            return ("compound", self.compound_body())
        if tag == TAG_INT_ARRAY:
            n = self.i32()
            return ("int_array", [self.i32() for _ in range(n)])
        if tag == TAG_LONG_ARRAY:
            n = self.i32()
            return ("long_array", [self.i64() for _ in range(n)])
        if tag == TAG_END:
            return ("end", None)
        raise ValueError(f"unknown tag {tag} at {self.i}")

    def compound_body(self) -> list[tuple[str, object]]:
        out: list[tuple[str, object]] = []
        while True:
            tag = self.u8()
            if tag == TAG_END:
                return out
            name = self.string()
            out.append((name, self.payload(tag)))

    def root(self):
        tag = self.u8()
        if tag != TAG_COMPOUND:
            raise ValueError(f"root is not compound: {tag}")
        name = self.string()
        return name, self.compound_body()


class NbtWriter:
    def __init__(self) -> None:
        self.buf = bytearray()

    def u8(self, v: int) -> None:
        self.buf.append(v & 0xFF)

    def i8(self, v: int) -> None:
        self.buf += struct.pack(">b", v)

    def i16(self, v: int) -> None:
        self.buf += struct.pack(">h", v)

    def i32(self, v: int) -> None:
        self.buf += struct.pack(">i", v)

    def i64(self, v: int) -> None:
        self.buf += struct.pack(">q", v)

    def f32(self, v: float) -> None:
        self.buf += struct.pack(">f", v)

    def f64(self, v: float) -> None:
        self.buf += struct.pack(">d", v)

    def string(self, s: str) -> None:
        raw = s.encode("utf-8")
        self.i16(len(raw))
        self.buf += raw

    def payload(self, value) -> None:
        kind = value[0]
        if kind == "byte":
            self.i8(value[1])
        elif kind == "short":
            self.i16(value[1])
        elif kind == "int":
            self.i32(value[1])
        elif kind == "long":
            self.i64(value[1])
        elif kind == "float":
            self.f32(value[1])
        elif kind == "double":
            self.f64(value[1])
        elif kind == "byte_array":
            raw = value[1]
            self.i32(len(raw))
            self.buf += raw
        elif kind == "string":
            self.string(value[1])
        elif kind == "list":
            inner, items = value[1], value[2]
            self.u8(inner)
            self.i32(len(items))
            for item in items:
                self.payload(item)
        elif kind == "compound":
            self.compound_body(value[1])
        elif kind == "int_array":
            items = value[1]
            self.i32(len(items))
            for i in items:
                self.i32(i)
        elif kind == "long_array":
            items = value[1]
            self.i32(len(items))
            for i in items:
                self.i64(i)
        else:
            raise ValueError(kind)

    def compound_body(self, fields: list[tuple[str, object]]) -> None:
        for name, value in fields:
            self.u8(tag_id(value[0]))
            self.string(name)
            self.payload(value)
        self.u8(TAG_END)

    def named_compound(self, name: str, fields: list[tuple[str, object]]) -> bytes:
        self.u8(TAG_COMPOUND)
        self.string(name)
        self.compound_body(fields)
        return bytes(self.buf)


def tag_id(kind: str) -> int:
    return {
        "byte": TAG_BYTE,
        "short": TAG_SHORT,
        "int": TAG_INT,
        "long": TAG_LONG,
        "float": TAG_FLOAT,
        "double": TAG_DOUBLE,
        "byte_array": TAG_BYTE_ARRAY,
        "string": TAG_STRING,
        "list": TAG_LIST,
        "compound": TAG_COMPOUND,
        "int_array": TAG_INT_ARRAY,
        "long_array": TAG_LONG_ARRAY,
    }[kind]


def json_to_nbt(value) -> object:
    if value is None:
        return ("byte", 0)
    if isinstance(value, bool):
        return ("byte", 1 if value else 0)
    if isinstance(value, int):
        if -2147483648 <= value <= 2147483647:
            return ("int", value)
        return ("long", value)
    if isinstance(value, float):
        return ("float", value)
    if isinstance(value, str):
        return ("string", value)
    if isinstance(value, dict):
        return ("compound", [(k, json_to_nbt(v)) for k, v in value.items()])
    if isinstance(value, list):
        if not value:
            return ("list", TAG_END, [])
        items = [json_to_nbt(v) for v in value]
        kinds = {item[0] for item in items}
        if len(kinds) == 1:
            kind = items[0][0]
            return ("list", tag_id(kind), items)
        # Vanilla wraps mixed lists as compounds; we shouldn't hit this.
        return ("list", TAG_COMPOUND, items)
    raise TypeError(type(value))


def load_old_order(path: Path) -> dict[str, list[str]]:
    raw = gzip.decompress(path.read_bytes())
    _, fields = NbtReader(raw).root()
    order: dict[str, list[str]] = {}
    for name, value in fields:
        if value[0] != "compound":
            continue
        names: list[str] = []
        for fname, fval in value[1]:
            if fname != "value" or fval[0] != "list":
                continue
            for entry in fval[2]:
                if entry[0] != "compound":
                    continue
                for ek, ev in entry[1]:
                    if ek == "name" and ev[0] == "string":
                        names.append(ev[1])
        order[name] = names
    return order


def load_json_registries(data_root: Path) -> dict[str, dict[str, dict]]:
    out: dict[str, dict[str, dict]] = {}
    for folder, registry in FOLDER_TO_REGISTRY.items():
        d = data_root / folder
        if not d.is_dir():
            continue
        entries = {}
        for p in sorted(d.glob("*.json")):
            entries[f"minecraft:{p.stem}"] = json.loads(p.read_text(encoding="utf-8"))
        out[registry] = entries
    biome_dir = data_root / "worldgen" / "biome"
    if biome_dir.is_dir():
        entries = {}
        for p in sorted(biome_dir.glob("*.json")):
            entries[f"minecraft:{p.stem}"] = json.loads(p.read_text(encoding="utf-8"))
        out["minecraft:worldgen/biome"] = entries
    return out


def build_codec(
    old_order: dict[str, list[str]], json_regs: dict[str, dict[str, dict]]
) -> list[tuple[str, object]]:
    fields: list[tuple[str, object]] = []
    seen = set()
    # Preserve previous codec registry order, then append brand-new registries.
    registry_order = list(old_order.keys())
    for registry in json_regs:
        if registry not in registry_order:
            registry_order.append(registry)

    for registry in registry_order:
        entries = json_regs.get(registry)
        if not entries:
            continue
        seen.add(registry)
        names = [n for n in old_order.get(registry, []) if n in entries]
        for n in entries:
            if n not in names:
                names.append(n)
        value_items = []
        for idx, name in enumerate(names):
            element = json_to_nbt(entries[name])
            value_items.append(
                (
                    "compound",
                    [
                        ("name", ("string", name)),
                        ("id", ("int", idx)),
                        ("element", element),
                    ],
                )
            )
        fields.append(
            (
                registry,
                (
                    "compound",
                    [("value", ("list", TAG_COMPOUND, value_items))],
                ),
            )
        )
    return fields


def main() -> int:
    root = Path(__file__).resolve().parents[1]
    old_codec = root / "crates" / "hollow-world" / "resources" / "dimension" / "codec_26_2.nbt"
    data_root = root / "target" / "mc-26.2" / "data"
    if not data_root.is_dir():
        print(f"missing {data_root}; extract 26.2 client datapack first", file=sys.stderr)
        return 1
    old_order = load_old_order(old_codec) if old_codec.is_file() else {}
    json_regs = load_json_registries(data_root)
    fields = build_codec(old_order, json_regs)
    raw = NbtWriter().named_compound("", fields)
    old_codec.write_bytes(gzip.compress(raw, mtime=0))
    print(f"wrote {old_codec} ({old_codec.stat().st_size} bytes, {len(fields)} registries)")
    for name, value in fields:
        n = len(value[1][0][1][2])
        print(f"  {name}: {n}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
