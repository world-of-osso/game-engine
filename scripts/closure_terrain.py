"""ADT auxiliary identities from chunks and pinned local DB2 exports.

Layouts: core/asset/adt_format/{adt_tex_water,adt_tex,adt/parsing}.rs;
joins: core/{ground_detail,liquid_data}.rs. MTXF contains flags, NOT FDIDs.
Resolution evidence replaces blanket MCNK/MH2O warnings, not missing bytes.
"""

from collections import defaultdict
import struct

from asset_closure import chunks, integers, records, string_at, u32
from closure_seeds import Catalogs, number, seed_named_tiles


WDT_GRID_SIZE = 64
WDT_SLOT_COUNT = WDT_GRID_SIZE * WDT_GRID_SIZE
WDT_TILE_KINDS = ("adt", "adt", "adt", "adt", "adt", "blp", "blp", "blp")


def wdt_tile_tables(table):
    main = table.get("MAIN")
    if main is None:
        raise ValueError("WDT missing MAIN")
    if len(main) != WDT_SLOT_COUNT * 8:
        raise ValueError(f"WDT MAIN requires {WDT_SLOT_COUNT * 8} bytes, got {len(main)}")
    maid = table.get("MAID")
    if maid is not None and len(maid) != WDT_SLOT_COUNT * 32:
        raise ValueError(f"WDT MAID requires {WDT_SLOT_COUNT * 32} bytes, got {len(maid)}")
    active = {i for i, row in enumerate(records(main, 8)) if u32(row) & 1}
    return active, records(maid, 32) if maid is not None else None


def expand_wdt(graph, fdid, data):
    table = dict(chunks(data, True))
    active, maid = wdt_tile_tables(table)
    for i, row in enumerate(records(table.get("MODF", b""), 64)):
        value = u32(row)
        flags = struct.unpack_from("<H", row, 56)[0]
        reason = f"WDT MODF[{i}]"
        if flags & 0x8:
            graph.add(value, "wmo", reason, fdid)
        else:
            graph.named(string_at(table.get("MWMO", b""), value), "wmo", reason, fdid)
    selection = graph.wdt_selections.get(graph.asset_key(fdid, "wdt"))
    if selection is not None:
        map_spec, named_tiles = selection
        if map_spec["tiles"] != "all":
            if any(
                not (0 <= x < WDT_GRID_SIZE and 0 <= y < WDT_GRID_SIZE)
                for x, y in named_tiles
            ):
                raise ValueError("selected WDT tile outside 64x64 grid")
            wanted = {y * WDT_GRID_SIZE + x for x, y in named_tiles}
            for i in sorted(wanted - active):
                graph.issue(
                    "inactive_wdt_tile", f"WDT MAIN tile {i % 64},{i // 64} inactive", fdid
                )
            active &= wanted
        if maid is None:
            tiles = [(i % WDT_GRID_SIZE, i // WDT_GRID_SIZE) for i in sorted(active)]
            seed_named_tiles(graph, map_spec, tiles, fdid)
    if maid is None:
        return
    for i in sorted(active):
        for column, (kind, value) in enumerate(zip(WDT_TILE_KINDS, integers(maid[i]))):
            if column == 0 and not value:
                graph.issue("missing_wdt_tile_root", f"WDT MAID tile {i % 64},{i // 64} root FDID zero", fdid)
            graph.add(value, kind, f"WDT MAID tile {i % 64},{i // 64} field {column}", fdid)


class TerrainReferences:
    def __init__(self, graph):
        self.graph = graph
        self.catalogs = Catalogs(graph)
        self.ground_catalog = Catalogs(graph, source=("db2/active", "wow")) if graph.receipt_audit else self.catalogs
        self.groups = {}
        self.liquid_catalogs = {}
        self.zone_music = None

    def liquid_catalog(self):
        if not self.graph.receipt_audit:
            return self.catalogs
        product = self.graph.active_asset["requested_product"]
        if product not in self.liquid_catalogs:
            directory = {
                "wow": "db2/active",
                "wow_classic_beta": "db2/1.60.1.70205",
            }[product]
            self.liquid_catalogs[product] = Catalogs(
                self.graph, source=(directory, product)
            )
        return self.liquid_catalogs[product]

    def grouped(self, name, key, catalogs=None):
        catalogs = self.catalogs if catalogs is None else catalogs
        identity = (catalogs, name, key)
        if identity not in self.groups:
            groups = defaultdict(list)
            for row in catalogs.rows(name):
                groups[number(row, key)].append(row)
            self.groups[identity] = groups
        return self.groups[identity]

    def require(self, name, key, parent, code="terrain_auxiliary_edges", catalogs=None):
        catalogs = self.catalogs if catalogs is None else catalogs
        row = catalogs.index(name).get(key)
        if row is None:
            self.graph.issue(
                code, f"{name} ID={key}: referenced metadata row absent", parent
            )
        return row

    def optional_ground_row(self, name, key, parent):
        row = self.ground_catalog.index(name).get(key)
        if self.ground_catalog.source:
            directory, _ = self.ground_catalog.source
            source = f"{directory}/{name}.csv"
        else:
            source = self.graph.seeds.get("table_paths", {}).get(
                name, f"db2/{self.graph.metadata_build}/{name}.csv"
            )
        if row is None and source in self.graph.inputs:
            self.graph.resolve(
                "terrain_optional_effect",
                parent,
                "not_needed",
                f"{name} ID={key} absent from hashed pinned CSV; core ground_detail.rs GroundEffects::texture / native ground_detail.rs model_fdids skip absent optional rows before any model request; metadata completeness is not certified",
            )
        elif row is None:
            self.graph.issue(
                "terrain_auxiliary_edges",
                f"{name} ID={key}: metadata file absent",
                parent,
            )
        return row

    def ground_effect(self, effect, parent):
        if effect in {0, 0xFFFF, 0xFFFFFFFF}:
            return False
        row = self.optional_ground_row("GroundEffectTexture", effect, parent)
        if row is None:
            return False
        needed = False
        ownership = {"product": "wow"} if self.graph.receipt_audit else {}
        for column in range(4):
            doodad = number(row, f"DoodadID_{column}")
            if not doodad:
                continue
            target = self.optional_ground_row("GroundEffectDoodad", doodad, parent)
            if target is not None:
                model = number(target, "ModelFileID")
                self.graph.add(
                    model,
                    "m2",
                    f"MCLY effect {effect} -> GroundEffectDoodad {doodad}",
                    parent,
                    **ownership,
                )
                needed = needed or bool(model)
        return needed

    def liquid(
        self,
        liquid_type,
        liquid_object,
        parent,
        source="MH2O",
        issue_code="terrain_auxiliary_edges",
    ):
        catalogs = self.liquid_catalog()
        if liquid_object >= 42:
            # Runtime deliberately uses the instance type for objects omitted by DB2
            # (including ocean object42); this is the existing liquid_data.rs rule.
            obj = catalogs.index("LiquidObject").get(liquid_object)
            if obj is not None:
                liquid_type = number(obj, "LiquidTypeID")
        row = self.require("LiquidType", liquid_type, parent, issue_code, catalogs)
        if row is None:
            return
        material = number(row, "MaterialID")
        self.require("LiquidMaterial", material, parent, issue_code, catalogs)
        for texture in self.grouped("LiquidTypeXTexture", "LiquidTypeID", catalogs).get(
            liquid_type, []
        ):
            self.graph.add(
                number(texture, "FileDataID"),
                "blp",
                f"{source} LiquidType {liquid_type} texture {texture['ID']}",
                parent,
            )
        if material in {2, 4}:
            self.graph.add(
                768431, "blob", f"LiquidMaterial {material} magma noise volume", parent
            )
        if material == 18:
            for fdid in [1797551, 1844666]:
                self.graph.add(
                    fdid, "blp", "LiquidMaterial18 environment/shore foam", parent
                )
        if material == 130:
            # The implemented renderer explicitly borrows legacy LiquidType5;
            # retain the authored PBR inputs AND those runtime dependencies.
            self.liquid(5, 0, parent, source, issue_code)

    def liquid_layers(self, payload):
        if len(payload) < 256 * 12:
            raise ValueError("MH2O header requires 256 12-byte chunk records")
        found = set()
        count = 0
        for offset in range(0, 256 * 12, 12):
            start, layers, _ = struct.unpack_from("<III", payload, offset)
            if layers and (start < 256 * 12 or start + layers * 24 > len(payload)):
                raise ValueError(
                    f"MH2O instances out of bounds at {start} count {layers}"
                )
            for index in range(layers):
                found.add(struct.unpack_from("<HH", payload, start + index * 24))
            count += layers
        return count, found

    def nested_references(self, payload, root):
        if root and payload:
            if len(payload) < 128:
                raise ValueError("root MCNK header requires 128 bytes")
            payload = payload[128:]
        effects, sounds, unknown, ignored = set(), set(), set(), set()
        geometry = {
            "MCVT",
            "MCNR",
            "MCCV",
            "MCLV",
            "MCSH",
            "MCAL",
            "MCRF",
            "MCRD",
            "MCRW",
            "MCBB",
            "MCDD",
            "MCMT",
            "MCQB",
        }
        for tag, block in chunks(payload, True):
            if tag == "MCLY":
                for row in records(block, 16):
                    effects.add(u32(row, 12))
            elif tag in {"MCSE", "ESCM"}:
                for row in records(block, 28):
                    sounds.add(u32(row))
            elif tag in {"MCLQ", "MPTX"}:
                ignored.add(tag)
            elif tag not in geometry:
                unknown.add(tag)
        return effects, sounds, unknown, ignored

    def sound(self, kit, parent):
        if not kit:
            return
        rows = self.grouped("SoundKitEntry", "SoundKitID").get(kit)
        if rows is None:
            self.graph.issue(
                "terrain_auxiliary_edges",
                f"MCSE SoundKit {kit}: entries absent",
                parent,
            )
            return
        for row in rows:
            fdid = number(row, "FileDataID")
            kind = self.graph.paths.get(fdid, "").rsplit(".", 1)[-1]
            if kind not in {"ogg", "mp3", "wav"}:
                kind = "audio"
            self.graph.add(fdid, kind, f"MCSE SoundKit {kit} entry {row['ID']}", parent)

    def expand(self, fdid, stream):
        table = dict(stream)
        effects, sounds, unknown, ignored = set(), set(), set(), set()
        root = "MHDR" in table
        if root and self.graph.seeds.get("maps"):
            if self.zone_music is None:
                from closure_music import ZoneMusic

                self.zone_music = ZoneMusic(self.graph)
            self.zone_music.expand(fdid, stream)
        mcnks = 0
        for tag, payload in stream:
            if tag == "MCNK":
                e, s, u, unused = self.nested_references(payload, root)
                effects.update(e)
                sounds.update(s)
                unknown.update(u)
                ignored.update(unused)
                mcnks += 1
        if root or effects:
            from closure_footsteps import seed_footsteps

            seed_footsteps(self.graph, fdid, effects=effects)
        before_mcnk = len(self.graph.unresolved)
        needs_models = False
        for effect in sorted(effects):
            needs_models = self.ground_effect(effect, fdid) or needs_models
        for kit in sorted(sounds):
            self.sound(kit, fdid)
        for tag in sorted(unknown):
            self.graph.issue(
                "terrain_auxiliary_edges",
                f"MCNK {tag}: external reference semantics unproved",
                fdid,
            )
        for tag in sorted(ignored):
            self.graph.resolve(
                "terrain_unused_chunk",
                fdid,
                "not_needed",
                f"MCNK {tag}: core adt/parsing.rs apply_mcnk_subchunk and adt_tex.rs parse_tex0_mcnk do not consume this chunk; native terrain requests no file from it. No Retail-format completeness claim.",
            )
        if mcnks and len(self.graph.unresolved) == before_mcnk:
            status = "resolved" if needs_models or sounds else "not_needed"
            self.graph.resolve(
                "terrain_auxiliary_edges",
                fdid,
                status,
                f"MCNK: inspected all {mcnks} chunks; MCLY effects={sorted(effects)}, MCSE kits={sorted(sounds)}; other known subchunks hold inline geometry/alpha/shadow/placement indices (core adt_format)",
            )
        if "MH2O" in table:
            count, liquids = self.liquid_layers(table["MH2O"])
            before_liquid = len(self.graph.unresolved)
            for liquid_type, liquid_object in sorted(liquids):
                self.liquid(liquid_type, liquid_object, fdid)
            if len(self.graph.unresolved) == before_liquid:
                self.graph.resolve(
                    "terrain_auxiliary_edges",
                    fdid,
                    "resolved" if count else "not_needed",
                    f"MH2O: {count} instances, type/object pairs={sorted(liquids)}; texture identities via LiquidObject -> LiquidType -> LiquidTypeXTexture and shader globals (core liquid_data.rs); zero FDIDs are procedural",
                )
        if "MTXF" in table:
            integers(table["MTXF"])
            self.graph.resolve(
                "terrain_texture_flags",
                fdid,
                "not_needed",
                "MTXF u32s are flags/scales, not texture FDIDs; MDID/MHID hold diffuse/height FDIDs (core adt_tex.rs)",
            )
