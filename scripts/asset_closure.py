#!/usr/bin/env python3
"""Read extracted bytes only. Never initialize CASC, extract, or access an install.

Binary layouts follow godot/core/src/asset/{adt,m2,wmo}_format. The manifest
is an audit, not a release certificate: absent bytes stop expansion explicitly;
legacy filenames and metadata build labels do NOT authenticate actual builds.
"""

import argparse
from collections import Counter, deque
from contextlib import closing
import hashlib
import json
from pathlib import Path
import struct
import sqlite3

ASCII_LOWER = str.maketrans("ABCDEFGHIJKLMNOPQRSTUVWXYZ", "abcdefghijklmnopqrstuvwxyz")
EXPANDABLE = {"adt", "m2", "wmo", "skel", "wdt"}
# The native FontString widget opens these exact paths, not numeric filenames.
RUNTIME_STARS_FDID = 130629
RUNTIME_PLANET_FDIDS = (186220, 4629581, 4629582)
RUNTIME_FONT_PATHS = {
    615958: "fonts/ARIALN.ttf",
    615960: "fonts/FRIZQT__.TTF",
    615962: "fonts/MORPHEUS.TTF",
}
DIRECTORIES = {
    "adt": "terrain",
    "wdt": "terrain",
    "wdl": "terrain",
    "blp": "textures",
    "blob": "textures",
    "ogg": "sounds",
    "mp3": "sounds",
    "wav": "sounds",
    "audio": "sounds",
}


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def ascii_lower(value):
    return value.translate(ASCII_LOWER)


def normalized(path):
    return ascii_lower(path.replace("\\", "/")).replace(".mdx", ".m2")


def chunks(data, reverse=False):
    offset = 0
    while offset < len(data):
        if offset + 8 > len(data):
            raise ValueError(f"truncated chunk header at {offset}")
        tag = data[offset : offset + 4]
        size = struct.unpack_from("<I", data, offset + 4)[0]
        end = offset + 8 + size
        if end > len(data):
            raise ValueError(f"truncated {tag!r} at {offset}")
        yield (tag[::-1] if reverse else tag).decode("ascii"), data[offset + 8 : end]
        offset = end


def records(data, stride):
    if len(data) % stride:
        raise ValueError(f"partial {stride}-byte record")
    return [data[i : i + stride] for i in range(0, len(data), stride)]


def u32(data, offset=0):
    return struct.unpack_from("<I", data, offset)[0]


def integers(data):
    return [u32(record) for record in records(data, 4)]


def string_at(data, offset):
    if offset >= len(data):
        raise ValueError(f"string offset {offset} outside {len(data)} bytes")
    end = data.find(b"\0", offset)
    if end < 0:
        raise ValueError("unterminated dependency path")
    return data[offset:end].decode("utf-8")


def read_listfile(path):
    # Preserve the candidate census, but reconstruct the runtime SQLite import:
    # INSERT OR REPLACE has unique constraints on BOTH fdid and lower_path.
    candidates, bindings, live_paths = {}, {}, {}
    with path.open(encoding="utf-8") as stream:
        for line in stream:
            fdid, logical = line.rstrip("\n").split(";", 1)
            fdid = int(fdid)
            lower = ascii_lower(logical)
            canonical = normalized(logical)
            candidates[fdid] = lower if canonical == lower else canonical
            previous_path = live_paths.pop(fdid, None)
            if previous_path is not None:
                bindings.pop(previous_path, None)
            previous_id = bindings.pop(lower, None)
            if previous_id is not None:
                live_paths.pop(previous_id, None)
            bindings[lower] = fdid
            live_paths[fdid] = lower
    return candidates, bindings


def read_local_listfile(path):
    by_fdid, by_path = {}, {}
    with closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        db.execute("BEGIN")
        for fdid, logical, lower in db.execute(
            "SELECT fdid,path,lower_path FROM local_listfile_entries"
        ):
            by_fdid[fdid] = normalized(logical)
            by_path[lower] = fdid
    return by_fdid, by_path


class RawByteGraph:
    """Producer/parser byte discovery, not a receipt-qualified offline audit."""

    receipt_audit = False

    def __init__(
        self, data, paths, product, metadata_build, runtime_paths=None, path_cache=None
    ):
        self.data = Path(data)
        self.paths = paths
        self.by_path = {}
        for fdid, path in paths.items():
            canonical = normalized(path)
            self.by_path.setdefault(
                path if canonical == path else canonical, []
            ).append(fdid)
        self.runtime_paths = (
            runtime_paths
            if runtime_paths is not None
            else {path: ids[-1] for path, ids in self.by_path.items()}
        )
        self.local_paths = {}
        self.local_bindings = {}
        self.product = product
        self.metadata_build = metadata_build
        self.assets = {}
        self.queue = deque()
        self.unresolved = set()
        self.resolved = set()
        self.terrain = None
        self.wdt_selections = {}
        self.wmo_root_flags = {}
        self.inputs = {}
        self.seeds = {}
        if path_cache is not None:
            self.input_file(path_cache)
            self.local_paths, self.local_bindings = read_local_listfile(path_cache)
            for path in self.local_bindings:
                self.by_path.setdefault(path, [])

    def logical_path(self, fdid):
        if fdid in self.local_paths:
            return self.local_paths[fdid]
        logical = self.paths.get(fdid)
        return logical if self.runtime_paths.get(logical) == fdid else None

    def issue(self, code, reason, fdid=None):
        self.unresolved.add((code, reason, fdid))

    def resolve(self, code, fdid, status, evidence):
        self.resolved.add((code, fdid, status, evidence))

    def input_file(self, path):
        relative = str(path.relative_to(self.data))
        if relative not in self.inputs:
            self.inputs[relative] = {
                "path": relative,
                "size": path.stat().st_size,
                "sha256": digest(path),
            }

    def asset_key(self, fdid, kind):
        return int(fdid), kind

    def wmo_context_key(self, fdid):
        return fdid

    def add(self, fdid, kind, reason, parent=None, alias=None, *, exact_path=None):
        if not fdid:
            return
        key = self.asset_key(fdid, kind)
        if exact_path is not None:
            key = (*key, exact_path)
        if key not in self.assets:
            self.assets[key] = {
                "fdid": int(fdid),
                "type": kind,
                "logical_path": self.logical_path(int(fdid)),
                "source_product": None,
                "requested_product": self.product,
                "metadata_build": self.metadata_build,
                "actual_build": None,
                "identity_status": "unverified",
                "edges": set(),
                "locations": set(),
            }
            self.queue.append(key)
        asset = self.assets[key]
        asset["edges"].add((parent, reason))
        if exact_path is not None:
            asset["locations"].add(exact_path)
        elif kind == "ttf":
            asset["locations"].add(RUNTIME_FONT_PATHS[int(fdid)])
        else:
            asset["locations"].add(f"{DIRECTORIES.get(kind, 'models')}/{fdid}.{kind}")
        if alias and alias not in asset["locations"]:
            asset["locations"].add(alias)
            if (
                asset.get("present") is False
                and kind in EXPANDABLE
                and (self.data / alias).is_file()
            ):
                self.queue.append(key)

    def add_flat(self, fdid, kind, reason, parent=None, *, exact_path=None):
        self.add(fdid, kind, reason, parent, exact_path=exact_path)

    def named(self, logical, kind, reason, parent):
        canonical = normalized(logical)
        ids = self.by_path.get(canonical, [])
        if canonical in self.local_bindings:
            selected = self.local_bindings[canonical]
            source = "persisted local-listfile row takes precedence (asset-resolver Listfile::lookup_path)"
        else:
            selected = self.runtime_paths.get(canonical)
            source = "last surviving SQLite INSERT OR REPLACE row, unique fdid/lower_path (asset-resolver listfile_cache.rs)"
        if selected is None:
            self.issue(
                "unmapped_path", f"{reason}: {logical}; no runtime binding", parent
            )
            return
        if len(ids) > 1 or selected not in ids:
            code = "ambiguous_path" if len(ids) > 1 else "runtime_path_override"
            self.resolve(
                code,
                parent,
                "resolved",
                f"{reason}: {logical}; candidates={ids}; selected FDID={selected}; {source}",
            )
        self.add(selected, kind, reason, parent)
        return selected

    def inspect(self, asset):
        found = []
        for location in sorted(asset["locations"]):
            path = self.data / location
            if path.is_file():
                found.append(
                    {
                        "path": location,
                        "size": path.stat().st_size,
                        "sha256": digest(path),
                    }
                )
        asset["present"] = bool(found)
        asset["present_files"] = found
        asset["size"] = found[0]["size"] if found else None
        asset["sha256"] = found[0]["sha256"] if found else None
        if len({file["sha256"] for file in found}) > 1:
            self.issue(
                "conflicting_local_bytes",
                f"{asset['type']} aliases differ",
                asset["fdid"],
            )
            return None
        return self.data / found[0]["path"] if found else None

    def discover(self):
        while self.queue:
            key = self.queue.popleft()
            asset = self.assets[key]
            path = self.inspect(asset)
            if asset["type"] not in EXPANDABLE:
                continue
            missing = (
                "missing_dependency_bytes",
                f"cannot expand {asset['type']}",
                asset["fdid"],
            )
            if not path:
                if not asset["present"]:
                    self.unresolved.add(missing)
                continue
            self.unresolved.discard(missing)
            try:
                self.expand(asset, path.read_bytes())
            except (ValueError, struct.error, UnicodeError) as error:
                self.issue("parse_error", f"{asset['type']}: {error}", asset["fdid"])

    def reinspect_assets(self):
        keys = sorted(self.assets)
        # An edge discovered after expansion can supply a runtime skin/skel alias.
        for key in keys:
            self.inspect(self.assets[key])
        return keys

    def asset_row(self, asset):
        row = dict(asset)
        row["locations"] = sorted(asset["locations"])
        row["edges"] = [
            {"parent_fdid": parent, "reason": reason}
            for parent, reason in sorted(
                asset["edges"], key=lambda edge: (edge[0] or 0, edge[1])
            )
        ]
        return row

    def run(self):
        self.discover()
        keys = self.reinspect_assets()
        return self.manifest([self.asset_row(self.assets[key]) for key in keys])

    def manifest(self, asset_rows, *, stream=False):
        assets = self.assets.values()
        unresolved_rows = self.unresolved_records()
        resolved_rows = self.resolved_records()
        return {
            "schema_version": 1,
            "tool_sha256": digest(Path(__file__)),
            "resolver_tool_sha256": {
                name: digest(Path(__file__).with_name(name))
                for name in [
                    "closure_contract.py",
                    "closure_seeds.py",
                    "closure_spell_seeds.py",
                    "closure_kit_effects.py",
                    "closure_emitters.py",
                    "closure_appearance.py",
                    "npc_bake.py",
                    "closure_cache_receipts.py",
                    "closure_music.py",
                    "closure_footsteps.py",
                    "closure_ui_roots.py",
                    "closure_terrain.py",
                    "closure_wmo_liquid.py",
                ]
            },
            "seeds": self.seeds,
            "inputs": sorted(self.inputs.values(), key=lambda row: row["path"]),
            "assets": asset_rows,
            "unresolved": unresolved_rows if stream else list(unresolved_rows),
            "resolved": resolved_rows if stream else list(resolved_rows),
            "summary": {
                "files": len(assets),
                "present": sum(a["present"] for a in assets),
                "missing": sum(not a["present"] for a in assets),
                "unresolved": len(self.unresolved),
                "unresolved_by_code": dict(
                    sorted(Counter(row[0] for row in self.unresolved).items())
                ),
                "resolved_by_code": dict(
                    sorted(Counter(r[0] for r in self.resolved).items())
                ),
                "unverified_identity": len(assets),
                "present_bytes": sum(a["size"] or 0 for a in assets),
                "by_type": dict(sorted(Counter(a["type"] for a in assets).items())),
            },
        }

    def unresolved_records(self):
        for code, reason, fdid in sorted(
            self.unresolved, key=lambda issue: (issue[0], issue[2] or 0, issue[1])
        ):
            yield {"code": code, "reason": reason, "fdid": fdid}

    def resolved_records(self):
        for code, fdid, status, evidence in sorted(
            self.resolved, key=lambda row: (row[0], row[1] or 0, row[2], row[3])
        ):
            yield {"code": code, "fdid": fdid, "status": status, "evidence": evidence}

    def expand(self, asset, data):
        kind, fdid = asset["type"], asset["fdid"]
        if kind in {"m2", "skel"}:
            self.expand_model(fdid, kind, data)
        elif kind == "adt":
            self.expand_adt(fdid, data)
        elif kind == "wmo":
            self.expand_wmo(asset, data)
        elif kind == "wdt":
            from closure_terrain import expand_wdt

            expand_wdt(self, fdid, data)

    def expand_model(self, fdid, kind, data):
        raw = data if data[:4] == b"MD20" else None
        texture_fdids = None
        for tag, payload in [] if raw is not None else chunks(data):
            if tag == "MD21":
                raw = payload
            elif tag in {"TXID", "SFID", "SKID"}:
                child_kind = {"TXID": "blp", "SFID": "skin", "SKID": "skel"}[tag]
                values = integers(payload)
                if tag == "TXID":
                    texture_fdids = values
                for i, value in enumerate(values):
                    alias = (
                        f"models/{fdid}{i:02}.skin"
                        if tag == "SFID" and fdid != RUNTIME_STARS_FDID
                        else None
                    )
                    if tag == "SKID":
                        alias = f"models/{fdid}.skel"
                    self.add(value, child_kind, f"{tag}[{i}]", fdid, alias)
            elif tag == "AFID":
                for row in records(payload, 8):
                    anim, variation, value = struct.unpack("<HHI", row)
                    self.add(value, "anim", f"AFID animation {anim}/{variation}", fdid)
            elif tag == "SKPD":
                # SKPD is four padding u32s followed by parent skeleton FDID.
                if len(payload) != 16:
                    raise ValueError("SKPD requires 16 bytes")
                self.add(u32(payload, 8), "skel", "SKPD parent skeleton", fdid)
            elif tag == "BFID":
                # Player customization uses the selected BFID; collect all alternatives.
                for index, value in enumerate(integers(payload)):
                    self.add(value, "bone", f"BFID[{index}]", fdid)
            elif tag == "PFID":
                if len(payload) != 4:
                    raise ValueError("PFID requires one 4-byte physics FDID")
                physics_fdid = u32(payload)
                if self.receipt_audit and physics_fdid:
                    # The native M2 model/collision readers do not open .phys files.
                    self.resolve(
                        "model_unused_physics", fdid, "not_needed",
                        f"PFID[0] FDID {physics_fdid}: no native PHYS reader",
                    )
                else:
                    self.add(physics_fdid, "phys", "PFID[0]", fdid)
        if kind == "m2":
            if raw is None or raw[:4] != b"MD20":
                raise ValueError("no MD20/MD21 model header")
            count, offset = struct.unpack_from("<II", raw, 0x50)
            if offset + count * 16 > len(raw):
                raise ValueError("M2 texture array out of bounds")
            for i in range(count):
                texture_type, flags, length, name_offset = struct.unpack_from(
                    "<IIII", raw, offset + i * 16
                )
                if length and texture_fdids is None:
                    self.named(
                        string_at(raw, name_offset),
                        "blp",
                        f"M2 named texture {i}",
                        fdid,
                    )
                elif length:
                    primary = texture_fdids[i] if i < len(texture_fdids) else None
                    self.resolve(
                        "named_identity_precedence",
                        fdid,
                        "not_needed",
                        f"M2 texture {i}: TXID is authoritative (FDID={primary}, zero/absent slot makes no texture request); stale filename is not requested (core m2_texture.rs)",
                    )
            # TXID references cover particle/ribbon textures too. Replacement types
            # are supplied by display/customization/item seeds, not guessed here.
            if len(raw) >= 0x130:
                from closure_emitters import expand_emitters

                expand_emitters(self, fdid, raw, texture_fdids)

    def expand_adt(self, fdid, data):
        stream = list(chunks(data, True))
        table = dict(stream)
        for tag in ["MDID", "MHID"]:
            for value in integers(table.get(tag, b"")):
                self.add(value, "blp", tag, fdid)
        diffuse_fdids = integers(table.get("MDID", b""))
        for index, path in enumerate(table.get("MTEX", b"").split(b"\0")):
            if not path:
                continue
            if "MDID" in table:
                primary = diffuse_fdids[index] if index < len(diffuse_fdids) else None
                self.resolve(
                    "named_identity_precedence",
                    fdid,
                    "not_needed",
                    f"ADT texture {index}: MDID is authoritative (FDID={primary}); zero/short slots never select MTEX filenames (native terrain/textures.rs); invalid diffuse slots are not certified renderable",
                )
            else:
                self.named(path.decode(), "blp", "ADT MTEX", fdid)
        for tag, stride, flag_offset, mask, names, indices, kind in [
            ("MDDF", 36, 34, 0x40, "MMDX", "MMID", "m2"),
            ("MODF", 64, 56, 0x8, "MWMO", "MWID", "wmo"),
        ]:
            offsets = integers(table.get(indices, b""))
            for i, row in enumerate(records(table.get(tag, b""), stride)):
                index = u32(row)
                flags = struct.unpack_from("<H", row, flag_offset)[0]
                if flags & mask:
                    self.add(index, kind, f"ADT {tag}[{i}]", fdid)
                elif index < len(offsets):
                    self.named(
                        string_at(table.get(names, b""), offsets[index]),
                        kind,
                        f"ADT {tag}[{i}]",
                        fdid,
                    )
                else:
                    self.issue("invalid_name_index", f"{tag}[{i}] index {index}", fdid)
        if self.terrain is None:
            from closure_terrain import TerrainReferences

            self.terrain = TerrainReferences(self)
        self.terrain.expand(fdid, stream)

    def expand_wmo(self, asset, data):
        fdid = asset["fdid"]
        table = dict(chunks(data, True))
        from closure_wmo_liquid import inherit_root, expand_liquid

        root_flags = None
        if "MOHD" in table:
            root_flags = struct.unpack_from("<H", table["MOHD"], 60)[0]
            from closure_footsteps import seed_footsteps, wmo_surface

            surface = wmo_surface(table)
            if surface is not None:
                seed_footsteps(self, fdid, surface=surface)
        groups = integers(table.get("GFID", b""))
        for i, value in enumerate(groups):
            if root_flags is not None:
                inherit_root(self, value, root_flags)
            self.add(value, "wmo", f"WMO GFID[{i}] (all LODs)", fdid)
        if "MOHD" in table and not groups:
            n_groups = u32(table["MOHD"], 4)
            logical = asset["logical_path"]
            for i in range(n_groups):
                if logical:
                    child = self.named(
                        logical[:-4] + f"_{i:03}.wmo", "wmo", f"WMO group {i}", fdid
                    )
                    inherit_root(self, child, root_flags)
                else:
                    self.issue("unnamed_wmo_group", f"group {i}", fdid)
        names = table.get("MOTX", b"")
        for i, row in enumerate(records(table.get("MOMT", b""), 64)):
            shader = u32(row, 4)
            # MOMT22/23 map to retail pixel19/20 (iWmoApi.h), not MOMT19/20.
            extra = {22: 3, 23: 6}.get(shader, 0)
            for offset in [12, 24, 36] + [40 + i * 4 for i in range(extra)]:
                value = u32(row, offset)
                if names:
                    # MOTX offset zero can name the first texture path.
                    logical = string_at(names, value)
                    if logical:
                        self.named(
                            logical,
                            "blp",
                            f"WMO MOMT[{i}] field {offset}",
                            fdid,
                        )
                elif value:
                    self.add(value, "blp", f"WMO MOMT[{i}] field {offset}", fdid)
            if u32(row, 4) > 23:
                self.issue(
                    "wmo_extended_material",
                    f"MOMT[{i}] shader {u32(row, 4)} auxiliary slots",
                    fdid,
                )
        if "MODI" in table:
            for i, value in enumerate(integers(table["MODI"])):
                self.add(value, "m2", f"WMO MODI[{i}] (all doodad sets)", fdid)
        else:
            for i, row in enumerate(records(table.get("MODD", b""), 40)):
                self.named(
                    string_at(table.get("MODN", b""), u32(row) & 0xFFFFFF),
                    "m2",
                    f"WMO MODD[{i}]",
                    fdid,
                )
        if "MOGP" in table:
            # Group's nested chunks start after the 68-byte MOGP header.
            nested = dict(chunks(table["MOGP"][68:], True))
            if "MLIQ" in nested:
                expand_liquid(self, fdid, table["MOGP"][:68], nested["MLIQ"])


def estimate_catalog(data, paths):
    """Broad listfile census, NOT authenticated/supported-content coverage.

    Missing bytes use the mean of present numeric-FDID files of that class.
    Local inventories may contain unrelated products/builds and skin aliases.
    No size information is invented for classes with no local sample.
    """
    classes = {}
    extensions = {
        "adt",
        "wdt",
        "wdl",
        "m2",
        "wmo",
        "skin",
        "skel",
        "anim",
        "blp",
        "ogg",
        "mp3",
    }
    for kind in sorted(extensions):
        ids = {fdid for fdid, path in paths.items() if path.endswith("." + kind)}
        roots = [data / DIRECTORIES.get(kind, "models")]
        if kind in {"ogg", "mp3"}:
            roots = [data / "sounds", data / "music"]
        inventory = [
            p
            for root in roots
            if root.is_dir()
            for p in root.rglob("*." + kind)
            if p.is_file()
        ]
        local_ids = {int(p.stem) for p in inventory if p.stem.isdecimal()} & ids
        local_bytes = sum(p.stat().st_size for p in inventory)
        matched_bytes = sum(
            p.stat().st_size
            for p in inventory
            if p.stem.isdecimal() and int(p.stem) in ids
        )
        missing = len(ids - local_ids)
        mean = matched_bytes // len(local_ids) if local_ids else None
        classes[kind] = {
            "listfile_files": len(ids),
            "local_files": len(inventory),
            "local_bytes": local_bytes,
            "legacy_numeric_id_matches": len(local_ids),
            "missing_file_estimate": missing,
            "sample_mean_bytes": mean,
            "missing_bytes_estimate": missing * mean if mean is not None else None,
            "total_bytes_estimate": len(ids) * mean if mean is not None else None,
        }
    return {
        "method": "Unfiltered listfile candidate superset across products/builds; not release closure. "
        "Missing/total byte estimates multiply count by local matched-file mean, which is biased. "
        "No compression estimate; unknown sizes are null. Local inventory is exact disk bytes, not authenticated coverage.",
        "classes": classes,
    }


def write_manifest(stream, result):
    """Emit the stable indent=2 JSON envelope with streamed asset and diagnostic arrays."""
    encoder = json.JSONEncoder(indent=2, sort_keys=True)
    stream.write("{")
    for index, key in enumerate(sorted(result)):
        stream.write(",\n  " if index else "\n  ")
        stream.write(encoder.encode(key) + ": ")
        if key in {"assets", "resolved", "unresolved"}:
            write_manifest_rows(stream, encoder, result[key])
        else:
            write_indented_value(stream, encoder, result[key], 2)
    stream.write("\n}\n")


def write_manifest_rows(stream, encoder, rows):
    stream.write("[")
    wrote_row = False
    for row in rows:
        stream.write(",\n    " if wrote_row else "\n    ")
        write_indented_value(stream, encoder, row, 4)
        wrote_row = True
    stream.write("\n  ]" if wrote_row else "]")


def write_indented_value(stream, encoder, value, indent):
    prefix = "\n" + " " * indent
    for chunk in encoder.iterencode(value):
        stream.write(chunk.replace("\n", prefix))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data", type=Path, required=True)
    parser.add_argument("--world-db", type=Path, required=True)
    parser.add_argument(
        "--config",
        type=Path,
        default=Path(__file__).with_name("closure-northshire.json"),
    )
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--estimate-output", type=Path)
    args = parser.parse_args()
    from closure_contract import load_contract
    from closure_seeds import seed_catalogs
    from closure_receipts import ReceiptClosure
    from runtime_listfile_bundle import RUNTIME_LISTFILE_FILES, verify_runtime_listfile

    try:
        load_contract()
    except ValueError as error:
        parser.error(str(error))

    config = json.loads(args.config.read_text())
    listfile_error = None
    try:
        paths, runtime_paths = verify_runtime_listfile(args.data, read_paths=True)
    except (OSError, ValueError) as error:
        listfile_error = str(error)
        paths, runtime_paths = {}, {}
    graph = ReceiptClosure(
        args.data,
        paths,
        config["product"],
        config["metadata_build"],
        runtime_paths=runtime_paths,
    )
    del paths, runtime_paths
    graph.input_file(args.data / "community-listfile.csv")
    if args.estimate_output:
        estimate = estimate_catalog(args.data, graph.paths)
        args.estimate_output.parent.mkdir(parents=True, exist_ok=True)
        args.estimate_output.write_text(
            json.dumps(estimate, indent=2, sort_keys=True) + "\n"
        )
    if listfile_error is not None:
        graph.issue("runtime_listfile_invalid", listfile_error)
    else:
        for relative in sorted(RUNTIME_LISTFILE_FILES):
            graph.input_file(args.data / relative)
    seed_catalogs(graph, args.world_db, config)
    result = graph.run(stream=True)
    result["config_sha256"] = digest(args.config)
    result["seed_tool_sha256"] = digest(Path(__file__).with_name("closure_seeds.py"))
    result["spell_seed_tool_sha256"] = digest(
        Path(__file__).with_name("closure_spell_seeds.py")
    )
    result["terrain_tool_sha256"] = digest(
        Path(__file__).with_name("closure_terrain.py")
    )
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with args.output.open("w") as stream:
        write_manifest(stream, result)
    print(json.dumps(result["summary"], sort_keys=True))
    # Audit output always written; unknown identity is deliberately not a certificate.
    return (
        1
        if result["summary"]["missing"]
        or result["summary"]["unresolved"]
        or result["summary"]["unverified_identity"]
        else 0
    )


if __name__ == "__main__":
    raise SystemExit(main())
