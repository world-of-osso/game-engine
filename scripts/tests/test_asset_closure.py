"""Concrete offline closure fixtures; no install, extractor, or network required."""

import hashlib
import importlib.util
import json
from pathlib import Path
import struct
import sys
import sqlite3
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location(
    "asset_closure", Path(__file__).parents[1] / "asset_closure.py"
)


def chunk(tag, payload, reverse=False):
    return (
        (tag[::-1] if reverse else tag).encode()
        + struct.pack("<I", len(payload))
        + payload
    )


def ints(*values):
    return struct.pack("<" + "I" * len(values), *values)


def wdt_fixture(active=(), maid_rows=None):
    main = bytearray(4096 * 8)
    for index in active:
        struct.pack_into("<I", main, index * 8, 1)
    payload = chunk("MAIN", main, True)
    if maid_rows is not None:
        maid = bytearray(4096 * 32)
        for index, row in maid_rows.items():
            struct.pack_into("<8I", maid, index * 32, *row)
        payload += chunk("MAID", maid, True)
    return payload


def model(*chunks):
    return chunk("MD21", b"MD20" + bytes(0x134)) + b"".join(chunks)


class ClosureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tool = importlib.util.module_from_spec(SPEC)
        SPEC.loader.exec_module(cls.tool)

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.data = Path(self.tmp.name)
        self.paths = {
            1: "world/maps/azeroth/azeroth_32_48_obj0.adt",
            2: "world/a.m2",
            3: "world/abbey.wmo",
            4: "world/abbey_000.wmo",
            5: "world/a00.skin",
            6: "world/a.skel",
            7: "world/a.anim",
            8: "textures/a.blp",
            9: "world/b.m2",
        }

    def put(self, path, data):
        dest = self.data / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)
        if dest.parent == self.data / 'db2/fixture' and dest.suffix == '.csv':
            from db2_route_fixture import write_retail_csv_routes
            write_retail_csv_routes(self.data, dest.parent)

    def closure(self, fdid=1, kind="adt"):
        tool = self.tool.RawByteGraph(
            self.data, self.paths, product="wow", metadata_build="fixture"
        )
        tool.add(fdid, kind, "fixture seed")
        return tool.run()

    def test_binary_chains_reach_fixed_point_and_preserve_all_edges(self):
        mddf = bytearray(36)
        struct.pack_into("<I", mddf, 0, 2)
        struct.pack_into("<H", mddf, 34, 0x40)
        modf = bytearray(64)
        struct.pack_into("<I", modf, 0, 3)
        struct.pack_into("<H", modf, 56, 0x8)
        self.put("terrain/1.adt", chunk("MDDF", mddf, True) + chunk("MODF", modf, True))
        self.put(
            "models/2.m2",
            model(
                chunk("SFID", ints(5)), chunk("SKID", ints(6)), chunk("TXID", ints(8))
            ),
        )
        self.put("models/200.skin", b"SKINfixture")
        self.put("models/2.skel", chunk("AFID", struct.pack("<HHI", 1, 0, 7)))
        self.put("models/7.anim", b"AFSBfixture")
        mat = bytearray(64)
        struct.pack_into("<I", mat, 12, 8)
        self.put(
            "models/3.wmo",
            chunk("GFID", ints(4), True)
            + chunk("MOMT", mat, True)
            + chunk("MODI", ints(9), True),
        )
        self.put("models/4.wmo", chunk("MVER", ints(17), True))
        self.put("models/9.m2", model(chunk("TXID", ints(8))))
        self.put("textures/8.blp", b"BLP2fixture")
        first = self.closure()
        self.assertEqual([a["fdid"] for a in first["assets"]], list(range(1, 10)))
        texture = next(a for a in first["assets"] if a["fdid"] == 8)
        self.assertEqual(len(texture["edges"]), 3)
        self.assertEqual(texture["sha256"], hashlib.sha256(b"BLP2fixture").hexdigest())
        self.assertEqual(first["summary"]["missing"], 0)
        self.assertEqual(first, self.closure())
        self.assertIsNone(texture["actual_build"])
        self.assertEqual(texture["identity_status"], "unverified")

    def test_wmo_gfid_groups_resolve_every_momt_texture_slot(self):
        self.put("models/3.wmo", chunk("GFID", ints(4, 5), True))
        texture_fields = [12, 24, 36, 40, 44, 48, 52, 56, 60]
        expected = {(3, "wmo"), (4, "wmo"), (5, "wmo")}
        for group_index, group_id in enumerate((4, 5)):
            names = bytearray()
            material = bytearray(64)
            struct.pack_into("<I", material, 4, 23)
            for slot, field in enumerate(texture_fields):
                texture_id = 10 + group_index * len(texture_fields) + slot
                logical = f"world/wmo/group{group_id}/material{slot}.blp"
                self.paths[texture_id] = logical
                offset = len(names)
                names.extend(logical.encode() + b"\0")
                self.put(
                    f"textures/{texture_id}.blp",
                    f"BLP2 {texture_id}".encode(),
                )
                expected.add((texture_id, "blp"))
                struct.pack_into("<I", material, field, offset)
            self.put(
                f"models/{group_id}.wmo",
                chunk("MOTX", bytes(names), True) + chunk("MOMT", material, True),
            )

        result = self.closure(3, "wmo")
        self.assertEqual(
            {(asset["fdid"], asset["type"]) for asset in result["assets"]},
            expected,
        )
        for group_index, group_id in enumerate((4, 5)):
            for slot, field in enumerate(texture_fields):
                texture_id = 10 + group_index * len(texture_fields) + slot
                texture = next(
                    asset for asset in result["assets"] if asset["fdid"] == texture_id
                )
                self.assertIn(
                    {"parent_fdid": group_id, "reason": f"WMO MOMT[0] field {field}"},
                    texture["edges"],
                )
        self.assertEqual(result["summary"]["missing"], 0)

    def test_missing_model_is_retained_and_marks_unexpanded_boundary(self):
        self.put("models/2.m2", model(chunk("SKID", ints(6))))
        result = self.closure(2, "m2")
        self.assertEqual(result["summary"]["missing"], 1)
        self.assertTrue(
            any(
                u["code"] == "missing_dependency_bytes" and u["fdid"] == 6
                for u in result["unresolved"]
            )
        )

    def test_named_adt_and_wmo_dependencies(self):
        mddf = bytearray(36)
        self.put(
            "terrain/1.adt",
            chunk("MMDX", b"world/a.m2\0", True)
            + chunk("MMID", ints(0), True)
            + chunk("MDDF", mddf, True),
        )
        self.put("models/2.m2", model())
        result = self.closure()
        self.assertEqual([a["fdid"] for a in result["assets"]], [1, 2])

    def test_malformed_chunk_and_unknown_named_edge_are_not_dropped(self):
        self.put("models/2.m2", b"MD21" + ints(100) + b"short")
        result = self.closure(2, "m2")
        self.assertTrue(any(u["code"] == "parse_error" for u in result["unresolved"]))
        self.put("terrain/1.adt", chunk("MTEX", b"textures/unknown.blp\0", True))
        result = self.closure()
        self.assertTrue(any(u["code"] == "unmapped_path" for u in result["unresolved"]))

    def test_skeleton_parent_cycle_terminates(self):
        self.put("models/6.skel", chunk("SKPD", ints(0, 0, 7, 0)))
        self.put("models/7.skel", chunk("SKPD", ints(0, 0, 6, 0)))
        result = self.closure(6, "skel")
        self.assertEqual([a["fdid"] for a in result["assets"]], [6, 7])

    def test_catalog_joins_display_item_and_spell_icons(self):
        sys.path.insert(0, str(Path(__file__).parents[1]))
        self.addCleanup(sys.path.pop, 0)
        import closure_seeds

        for name, text in {
            "CreatureDisplayInfo": "ID,ModelID,TextureVariationFileDataID_0\n10,20,8\n",
            "CreatureModelData": "ID,FileDataID\n20,2\n",
            "ItemDisplayInfo": "ID,ModelResourcesID_0,ModelMaterialResourcesID_0\n30,40,50\n",
            "ModelFileData": "FileDataID,ModelResourcesID\n9,40\n",
            "TextureFileData": "FileDataID,MaterialResourcesID\n8,50\n",
            "ItemDisplayInfoMaterialRes": "ID,ItemDisplayInfoID,MaterialResourcesID\n1,30,50\n",
            "SpellMisc": "ID,SpellID,DifficultyID,SpellIconFileDataID,ActiveIconFileDataID\n1,100,0,8,0\n",
        }.items():
            self.put(f"db2/fixture/{name}.csv", text.encode())
        graph = self.tool.RawByteGraph(self.data, self.paths, "wow", "fixture")
        catalogs = closure_seeds.Catalogs(graph)
        closure_seeds.seed_displays(graph, catalogs, [10])
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        db.execute("create table content_item (ID integer, DisplayInfoID integer)")
        db.execute("insert into content_item values (200,30)")
        closure_seeds.seed_items(graph, catalogs, db, [200])
        closure_seeds.seed_icons(graph, catalogs, [100])
        result = graph.run()
        self.assertEqual([a["fdid"] for a in result["assets"]], [2, 8, 9])
        self.assertEqual(
            len(next(a for a in result["assets"] if a["fdid"] == 8)["edges"]), 3
        )
        self.assertFalse(
            any(u["code"] == "missing_metadata_row" for u in result["unresolved"])
        )

    def test_spell_misc_absent_source_row_is_not_a_required_icon_join(self):
        sys.path.insert(0, str(Path(__file__).parents[1]))
        self.addCleanup(sys.path.pop, 0)
        import closure_seeds

        # Retail 70961: named spell 100764 has no readable SpellMisc row;
        # Legion Portal 245234 has base row 219040 and a negative active icon.
        self.put(
            "db2/fixture/SpellMisc.csv",
            b"ID,SpellID,DifficultyID,SpellIconFileDataID,ActiveIconFileDataID\n219040,245234,0,607512,-1\n",
        )
        graph = self.tool.RawByteGraph(self.data, self.paths, "wow", "fixture")
        closure_seeds.seed_icons(graph, closure_seeds.Catalogs(graph), [100764, 245234])
        self.assertEqual(set(graph.assets), {(607512, "blp")})
        self.assertEqual(
            graph.unresolved,
            {
                (
                    "source_spell_misc_absent",
                    "SpellMisc SpellID=100764 DifficultyID=0: no readable base row; "
                    "native requests no icon from SpellMisc",
                    None,
                )
            },
        )

    def test_late_owner_alias_expands_a_previously_missing_skeleton(self):
        self.put("models/2.m2", model(chunk("SKID", ints(6))))
        self.put("models/2.skel", chunk("AFID", struct.pack("<HHI", 1, 0, 7)))
        self.put("models/7.anim", b"AFSBfixture")
        graph = self.tool.RawByteGraph(self.data, self.paths, "wow", "fixture")
        graph.add(6, "skel", "ChrModel skeleton seed")
        graph.add(2, "m2", "body seed")
        result = graph.run()
        self.assertEqual([a["fdid"] for a in result["assets"]], [2, 6, 7])
        self.assertFalse(
            any(u["code"] == "missing_dependency_bytes" for u in result["unresolved"])
        )

    def test_explicit_metadata_sources_require_a_routed_runtime_path(self):
        sys.path.insert(0, str(Path(__file__).parents[1]))
        self.addCleanup(sys.path.pop, 0)
        import closure_seeds

        from db2_route_fixture import write_retail_csv_routes

        self.put('ModelFileData.csv', b'FileDataID,ModelResourcesID\n99,40\n')
        self.put('db2/active/ModelFileData.csv', b'FileDataID,ModelResourcesID\n9,40\n')
        write_retail_csv_routes(self.data)
        graph = self.tool.RawByteGraph(self.data, self.paths, 'wow', 'fixture')
        graph.seeds = {'table_paths': {'ModelFileData': 'ModelFileData.csv'}}
        self.assertEqual(closure_seeds.Catalogs(graph).rows('ModelFileData'), [])
        self.assertTrue(any('no aliases route for ModelFileData.csv' in reason
                            for _, reason, _ in graph.unresolved))
        graph.seeds = {'table_paths': {'ModelFileData': 'db2/active/ModelFileData.csv'}}
        rows = closure_seeds.Catalogs(graph).rows('ModelFileData')
        self.assertEqual(rows, [{'FileDataID': '9', 'ModelResourcesID': '40'}])

    def test_player_requirement_gates_select_a_real_human_choice(self):
        sys.path.insert(0, str(Path(__file__).parents[1]))
        self.addCleanup(sys.path.pop, 0)
        import closure_seeds

        self.put(
            "db2/fixture/ChrCustomizationReq.csv",
            b"ID,ReqType,ClassMask,RaceMasks_0,RaceMasks_1\n141,3,-1,-1,-1\n12,2,0,-1,-1\n",
        )
        dbpath = self.data / "cache/customization-v6.sqlite"
        dbpath.parent.mkdir()
        db = sqlite3.connect(dbpath)
        db.executescript("""
            CREATE TABLE options (id, chr_model_id, order_index, requirement_id);
            CREATE TABLE choices (id, option_id, order_index, requirement_id, visibility_requirement_id);
            CREATE TABLE elements (choice_id, related_choice_id, material_id, skinned_model_id, has_unsupported_effects);
            CREATE TABLE materials (id,material_resources_id);
            CREATE TABLE texture_fdids (material_resources_id,file_data_id);
            CREATE TABLE skinned_models (id,collection_fdid);
            INSERT INTO options VALUES (10,1,0,0),(11,1,1,12);
            INSERT INTO choices VALUES (20,10,0,141,0),(21,10,1,141,0),(22,11,0,12,0);
            INSERT INTO elements VALUES (20,0,1,0,0);
            INSERT INTO materials VALUES (1,50);
            INSERT INTO texture_fdids VALUES (50,8);
        """)
        db.close()
        graph = self.tool.RawByteGraph(self.data, self.paths, "wow", "fixture")
        # Production keeps an older cache alongside the versioned native cache.
        legacy = dbpath.with_name("customization.sqlite")
        legacy.write_bytes(dbpath.read_bytes())
        with sqlite3.connect(legacy) as stale:
            stale.execute("UPDATE texture_fdids SET file_data_id=99")
        graph.seeds = {"customization_cache": "cache/customization-v6.sqlite"}
        choices = closure_seeds.seed_customizations(graph, 1, "default")
        self.assertEqual(choices, [20])
        self.assertEqual([a["fdid"] for a in graph.run()["assets"]], [8])
        with sqlite3.connect(self.data / "cache/npc_appearance.sqlite") as npc:
            npc.executescript("""
                CREATE TABLE appearances (display_id, baked_texture_fdid);
                CREATE TABLE choices (display_id, choice_id);
                INSERT INTO appearances VALUES (123, 0);
                INSERT INTO choices VALUES (123, 20);
            """)
        npc_graph = self.tool.RawByteGraph(self.data, self.paths, "wow", "fixture")
        npc_graph.seeds = dict(graph.seeds)
        closure_seeds.seed_npc_appearance(npc_graph, [123])
        manifest = npc_graph.run()
        self.assertEqual([a["fdid"] for a in manifest["assets"]], [8])

        # A bundle reconstructed solely from manifest inputs must still derive
        # the NPC's choice-dependent texture, without a player seed.
        bundle = self.data / "bundle"
        for row in manifest["inputs"]:
            source = self.data / row["path"]
            destination = bundle / row["path"]
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes(source.read_bytes())
        restored = self.tool.RawByteGraph(bundle, self.paths, "wow", "fixture")
        restored.seeds = dict(graph.seeds)
        closure_seeds.seed_npc_appearance(restored, [123])
        self.assertEqual(restored.run()["assets"], manifest["assets"])

    def test_catalog_size_census_labels_missing_bytes_as_estimates(self):
        self.put("textures/8.blp", b"BLP2fixture")
        result = self.tool.estimate_catalog(self.data, self.paths)
        self.assertEqual(result["classes"]["blp"]["listfile_files"], 1)
        self.assertEqual(result["classes"]["blp"]["local_files"], 1)
        self.assertEqual(result["classes"]["blp"]["local_bytes"], 11)
        self.assertEqual(result["classes"]["m2"]["missing_file_estimate"], 2)
        self.assertIsNone(result["classes"]["m2"]["missing_bytes_estimate"])

    def test_wmo_extended_shader_materials_are_dependencies(self):
        # MOMT23 maps to pixel20; raw MOMT20 is a different renderer case.
        material = bytearray(64)
        struct.pack_into("<I", material, 4, 23)
        struct.pack_into("<I", material, 60, 8)
        self.put("models/3.wmo", chunk("MOMT", material, True))
        result = self.closure(3, "wmo")
        self.assertEqual([a["fdid"] for a in result["assets"]], [3, 8])

    def test_wmo_momt22_reads_its_six_sampled_textures_not_later_runtime_words(self):
        material = bytearray(64)
        struct.pack_into("<I", material, 4, 22)
        for offset, fdid in zip([12, 24, 36, 40, 44, 48], range(80, 86)):
            struct.pack_into("<I", material, offset, fdid)
        struct.pack_into("<I", material, 60, 999)
        self.put("models/3.wmo", chunk("MOMT", material, True))
        result = self.closure(3, "wmo")
        self.assertEqual([a["fdid"] for a in result["assets"]], [3, *range(80, 86)])

    def test_wmo_nonextended_momt19_and20_do_not_turn_unused_values_into_assets(self):
        for shader in [19, 20]:
            with self.subTest(shader=shader):
                material = bytearray(64)
                struct.pack_into("<I", material, 4, shader)
                struct.pack_into("<I", material, 12, 8)
                for offset in [40, 44, 48, 52, 56, 60]:
                    struct.pack_into("<I", material, offset, 999)
                self.put("models/3.wmo", chunk("MOMT", material, True))
                result = self.closure(3, "wmo")
                self.assertEqual([a["fdid"] for a in result["assets"]], [3, 8])

    def test_different_alias_bytes_are_not_accepted(self):
        self.put("models/2.m2", model(chunk("SFID", ints(5))))
        self.put("models/200.skin", b"SKINone")
        self.put("models/5.skin", b"SKINtwo")
        result = self.closure(2, "m2")
        self.assertTrue(
            any(u["code"] == "conflicting_local_bytes" for u in result["unresolved"])
        )


if __name__ == "__main__":
    unittest.main()
