import csv
import hashlib
import json
import sqlite3
import struct
import tempfile
import unittest
from contextlib import closing
from pathlib import Path

from scripts import import_forever_skyborne as importer
from scripts.tests.db2_route_fixture import write_retail_csv_routes


class ForeverNpcDisplayTests(unittest.TestCase):
    def tables(self):
        return {
            "CreatureDisplayInfo": [
                {
                    "ID": 10,
                    "ModelID": 1,
                    "ExtendedDisplayInfoID": 0,
                    "CreatureModelScale": 1,
                    "TextureVariationFileDataID_0": 300,
                },
                {
                    "ID": 136968,
                    "ModelID": 1,
                    "ExtendedDisplayInfoID": 20,
                    "CreatureModelScale": 1,
                    "TextureVariationFileDataID_0": 301,
                },
                {
                    "ID": 139694,
                    "ModelID": 1,
                    "ExtendedDisplayInfoID": 21,
                    "CreatureModelScale": 1,
                },
            ],
            "CreatureModelData": [{"ID": 1, "FileDataID": 7478494, "ModelScale": 1}],
            "CreatureDisplayInfoExtra": [
                {
                    "ID": 20,
                    "DisplayRaceID": 95,
                    "DisplaySexID": 1,
                    "DisplayClassID": 1,
                    "Flags": 0,
                    "BakeMaterialResourcesID": 400,
                    "HDBakeMaterialResourcesID": 401,
                },
                {
                    "ID": 21,
                    "DisplayRaceID": 95,
                    "DisplaySexID": 1,
                    "DisplayClassID": 1,
                    "Flags": 0,
                    "BakeMaterialResourcesID": 402,
                    "HDBakeMaterialResourcesID": 402,
                },
            ],
            "CreatureDisplayInfoOption": [
                {
                    "CreatureDisplayInfoExtraID": 20,
                    "ChrCustomizationOptionID": 1,
                    "ChrCustomizationChoiceID": 50,
                }
            ],
            "CreatureDisplayInfoGeosetData": [
                {"CreatureDisplayInfoID": 136968, "GeosetIndex": 2, "GeosetValue": 3}
            ],
            "NPCModelItemSlotDisplayInfo": [
                {"NpcModelID": 20, "ItemDisplayInfoID": 60, "ItemSlot": 0}
            ],
            "ItemDisplayInfo": [
                {"ID": 60, "ModelResourcesID_0": 500, "ModelMaterialResourcesID_0": 403}
            ],
            "ItemDisplayInfoMaterialRes": [
                {"ItemDisplayInfoID": 60, "MaterialResourcesID": 404}
            ],
            "ModelFileData": [{"ModelResourcesID": 500, "FileDataID": 700}],
            "TextureFileData": [
                {"MaterialResourcesID": material, "FileDataID": texture, "UsageType": 0}
                for material, texture in [
                    (400, 800),
                    (401, 801),
                    (402, 802),
                    (403, 803),
                    (404, 804),
                    (405, 805),
                ]
            ],
            "ChrCustomizationElement": [
                {
                    "ChrCustomizationChoiceID": 50,
                    "ChrCustomizationMaterialID": 90,
                    "ChrCustomizationSkinnedModelID": 91,
                }
            ],
            "ChrCustomizationMaterial": [{"ID": 90, "MaterialResourcesID": 405}],
            "ChrCustomizationSkinnedModel": [{"ID": 91, "CollectionsFileDataID": 701}],
        }

    def test_npc_asset_selection_requires_active_gear_routes_and_bytes(self):
        with tempfile.TemporaryDirectory() as directory:
            data = Path(directory)
            active = data / 'db2/active'
            active.mkdir(parents=True)
            tables = self.ailee_tables()
            (active / 'CreatureDisplayInfo.csv').write_text('ID\n10\n')
            for name in importer.npc.GEAR_KEYS:
                path = active / f'{name}.csv'
                rows = tables[name]
                with path.open('w', newline='') as stream:
                    writer = csv.DictWriter(stream, fieldnames=rows[0].keys())
                    writer.writeheader()
                    writer.writerows(rows)
                (data / path.name).write_bytes(path.read_bytes())
            (data / 'community-listfile.csv').write_text('7478494;creature/example_hd.m2\n')
            write_retail_csv_routes(data)

            def selected_assets():
                roots, errors, _, _ = importer.npc.read_npc_import_inputs(data, {136968}, tables)
                self.assertEqual(errors, {})
                return roots[136968]

            expected = selected_assets()
            self.assertIn((700, 'm2'), expected)
            self.assertIn((803, 'blp'), expected)
            loose = data / 'ModelFileData.csv'
            loose.write_text(loose.read_text().replace('700', '1700'))
            loose = data / 'TextureFileData.csv'
            loose.write_text(loose.read_text().replace('803', '1803'))
            self.assertEqual(selected_assets(), expected)

            index = active / 'receipt-routes.json'
            saved_index = index.read_text()
            for name in importer.npc.GEAR_KEYS:
                path = active / f'{name}.csv'
                with self.subTest(table=name):
                    routes = json.loads(saved_index)
                    del routes['tables'][path.name]
                    index.write_text(json.dumps(routes))
                    with self.assertRaisesRegex(ValueError, f'no tables route for {path.name}'):
                        selected_assets()
                    index.write_text(saved_index)
                    saved = path.read_bytes()
                    path.write_bytes(saved + b'\n')
                    with self.assertRaisesRegex(ValueError, f'{path.name}: SHA-256 differs'):
                        selected_assets()
                    path.write_bytes(saved)

    def ailee_tables(self):
        tables = self.tables()
        tables["CreatureDisplayInfo"][1]["ExtendedDisplayInfoID"] = 162359
        tables["CreatureDisplayInfoExtra"][0].update(
            ID=162359,
            DisplayClassID=0,
            BakeMaterialResourcesID=0,
            HDBakeMaterialResourcesID=1067698,
        )
        tables["CreatureDisplayInfoOption"][0]["CreatureDisplayInfoExtraID"] = 162359
        tables["NPCModelItemSlotDisplayInfo"][0].update(
            NpcModelID=162359, ItemDisplayInfoID=735014
        )
        tables["ItemDisplayInfo"][0]["ID"] = 735014
        tables["ItemDisplayInfoMaterialRes"][0].update(
            ItemDisplayInfoID=735014, MaterialResourcesID=1102747
        )
        tables["TextureFileData"].append(
            {"MaterialResourcesID": 1067698, "FileDataID": 7352105, "UsageType": 0}
        )
        return tables

    def test_ailee_authored_hd_bake_does_not_require_unused_component_material(self):
        tables = self.ailee_tables()
        assets, failures = importer.npc_asset_roots(tables, {136968}, set(), {})
        self.assertEqual(failures, {})
        self.assertEqual(
            assets[136968],
            {
                (7478494, "m2"),
                (301, "blp"),
                (7352105, "blp"),
                (700, "m2"),
                (803, "blp"),
                (701, "m2"),
                (805, "blp"),
            },
        )
        rows = importer.npc.npc_appearance_rows(tables, {136968}, {})
        self.assertEqual(rows[0], [(136968, 95, 1, 0, 7352105)])
        self.assertEqual(rows[1], [(136968, 50)])
        self.assertEqual(rows[2], [(136968, 2, 3)])

    def test_ailee_bake_keeps_missing_attachment_dependencies_strict(self):
        for table, resource, message in (
            ("ModelFileData", 500, "missing ModelFileData model resources [500]"),
            (
                "TextureFileData",
                403,
                "missing TextureFileData material resources [403]",
            ),
        ):
            with self.subTest(table=table):
                tables = self.ailee_tables()
                key = (
                    "ModelResourcesID"
                    if table == "ModelFileData"
                    else "MaterialResourcesID"
                )
                tables[table] = [row for row in tables[table] if row[key] != resource]
                _, failures = importer.npc_asset_roots(tables, {136968}, set(), {})
                self.assertEqual(failures, {136968: [message]})

    def test_ailee_without_selected_bake_requires_component_material(self):
        tables = self.ailee_tables()
        tables["CreatureDisplayInfoExtra"][0]["HDBakeMaterialResourcesID"] = 0
        tables["CreatureDisplayInfoExtra"][0]["BakeMaterialResourcesID"] = 400
        _, failures = importer.npc_asset_roots(
            tables, {136968}, set(), {7478494: "skybornefemale_hd.m2"}
        )
        self.assertEqual(
            failures,
            {136968: ["missing TextureFileData material resources [1102747]"]},
        )

    def test_no_bake_keeps_resolved_component_assets(self):
        tables = self.tables()
        tables["CreatureDisplayInfoExtra"][0]["HDBakeMaterialResourcesID"] = 0
        assets, failures = importer.npc_asset_roots(
            tables, {136968}, set(), {7478494: "skybornefemale_hd.m2"}
        )
        self.assertEqual(failures, {})
        self.assertEqual(
            assets[136968],
            {
                (7478494, "m2"),
                (301, "blp"),
                (700, "m2"),
                (803, "blp"),
                (804, "blp"),
                (701, "m2"),
                (805, "blp"),
            },
        )

    def test_ailee_unresolved_bake_keeps_component_validation_strict(self):
        for fdids in ([], [0], [7352105, 7352106]):
            with self.subTest(fdids=fdids):
                tables = self.ailee_tables()
                tables["TextureFileData"] = [
                    row
                    for row in tables["TextureFileData"]
                    if row["MaterialResourcesID"] != 1067698
                ] + [
                    {"MaterialResourcesID": 1067698, "FileDataID": fdid, "UsageType": 0}
                    for fdid in fdids
                ]
                _, failures = importer.npc_asset_roots(tables, {136968}, set(), {})
                self.assertEqual(
                    failures,
                    {
                        136968: [
                            f"unresolved/ambiguous baked material 1067698: {fdids}",
                            "missing TextureFileData material resources [1102747]",
                        ]
                    },
                )

    def test_unnamed_body_uses_exclusive_authored_hd_bake(self):
        tables = self.tables()
        tables["CreatureModelData"][0]["FileDataID"] = 990100
        tables["CreatureDisplayInfoExtra"][0]["BakeMaterialResourcesID"] = 0
        assets, failures = importer.npc_asset_roots(tables, {136968, 139694}, set(), {})
        self.assertIn((801, "blp"), assets[136968])
        self.assertNotIn((800, "blp"), assets[136968])
        self.assertNotIn(136968, failures)
        self.assertIn("no exclusive authored HD bake", failures[139694][0])
        rows = importer.npc.npc_appearance_rows(tables, {136968}, {})
        self.assertEqual(rows[0], [(136968, 95, 1, 1, 801)])

    def test_npc_assets_follow_display_body_bake_customization_and_items(self):
        assets, failures = importer.npc_asset_roots(
            self.tables(),
            {10, 136968, 139694},
            {10},
            {7478494: "character/skyborne/female/skybornefemale_hd.m2"},
        )
        self.assertEqual(set(assets), {136968, 139694})
        self.assertEqual(failures, {})
        self.assertEqual(
            assets[136968],
            {
                (7478494, "m2"),
                (301, "blp"),
                (801, "blp"),
                (803, "blp"),
                (805, "blp"),
                (700, "m2"),
                (701, "m2"),
            },
        )
        self.assertEqual(assets[139694], {(7478494, "m2"), (802, "blp")})

    def test_declared_extra_is_not_an_ordinary_display_when_table_missing(self):
        tables = self.tables()
        del tables["CreatureDisplayInfoExtra"]
        assets, failures = importer.npc_asset_roots(
            tables, {136968}, set(), {7478494: "skybornefemale.m2"}
        )
        self.assertTrue({(7478494, "m2"), (301, "blp")} <= assets[136968])
        self.assertIn("CreatureDisplayInfoExtra", failures[136968][0])

    def test_missing_referenced_material_is_reported_for_its_display(self):
        tables = self.tables()
        tables["TextureFileData"] = [
            row
            for row in tables["TextureFileData"]
            if row["MaterialResourcesID"] != 405
        ]
        assets, failures = importer.npc_asset_roots(
            tables, {136968}, set(), {7478494: "skybornefemale.m2"}
        )
        self.assertIn((7478494, "m2"), assets[136968])
        self.assertIn("405", "; ".join(failures.get(136968, [])))

    def test_gear_overlay_keeps_whole_retail_resource_groups(self):
        forever = self.tables()
        retail = {
            "ItemDisplayInfo": [
                {"ID": 60, "ModelResourcesID_0": 501, "ModelMaterialResourcesID_0": 406}
            ],
            "ModelFileData": [{"ModelResourcesID": 501, "FileDataID": 710}],
            "TextureFileData": [{"MaterialResourcesID": 406, "FileDataID": 810}],
            "ItemDisplayInfoMaterialRes": [],
        }
        forever["ModelFileData"].append({"ModelResourcesID": 501, "FileDataID": 999})
        forever["TextureFileData"].append(
            {"MaterialResourcesID": 406, "FileDataID": 998}
        )
        merged = importer.npc.overlay_gear_tables(forever, retail)
        assets = importer.npc.collect_item_assets(
            {60},
            merged,
            importer.npc.group_rows(merged, "TextureFileData", "MaterialResourcesID"),
        )
        self.assertEqual(assets, {(710, "m2"), (810, "blp")})
        self.assertEqual(forever["ItemDisplayInfo"][0]["ModelResourcesID_0"], 500)

    def test_declared_item_model_resource_missing_is_reported(self):
        tables = self.tables()
        tables["ModelFileData"] = []
        _, failures = importer.npc_asset_roots(
            tables, {136968}, set(), {7478494: "skybornefemale.m2"}
        )
        self.assertIn("500", "; ".join(failures.get(136968, [])))

    def test_one_missing_item_does_not_hide_other_items_assets(self):
        tables = self.tables()
        tables["NPCModelItemSlotDisplayInfo"].append(
            {"NpcModelID": 20, "ItemDisplayInfoID": 999, "ItemSlot": 3}
        )
        assets, failures = importer.npc_asset_roots(
            tables, {136968}, set(), {7478494: "skybornefemale.m2"}
        )
        self.assertIn("999", "; ".join(failures[136968]))
        self.assertIn((700, "m2"), assets[136968])
        self.assertIn((803, "blp"), assets[136968])

    def test_zero_model_fdid_rejects_hd_only_bake_in_both_paths(self):
        tables = self.tables()
        tables["CreatureModelData"][0]["FileDataID"] = 0
        tables["CreatureDisplayInfoExtra"][0]["BakeMaterialResourcesID"] = 0
        assets, failures = importer.npc_asset_roots(tables, {136968}, set(), {})
        self.assertEqual(assets, {})
        self.assertEqual(failures, {136968: ["missing CreatureModelData ModelID 1"]})
        with self.assertRaisesRegex(
            ValueError, "display 136968: missing CreatureModelData ModelID 1"
        ):
            importer.npc.npc_appearance_rows(tables, {136968}, {})

    def test_missing_model_and_requested_display_fail_explicitly(self):
        tables = self.tables()
        tables["CreatureModelData"] = []
        _, failures = importer.npc_asset_roots(tables, {136968, 999999}, set(), {})
        self.assertIn("ModelID 1", failures[136968][0])
        self.assertIn("CreatureDisplayInfo", failures[999999][0])

    def test_appearance_rows_keep_actual_model_bake_and_display_geosets(self):
        rows = importer.npc.npc_appearance_rows(
            self.tables(), {136968, 139694}, {7478494: "skybornefemale.m2"}
        )
        self.assertEqual(rows[0], [(136968, 95, 1, 1, 800), (139694, 95, 1, 1, 802)])
        self.assertEqual(rows[1], [(136968, 50)])
        self.assertEqual(rows[2], [(136968, 2, 3)])
        self.assertEqual(rows[3], [(136968, 1), (139694, 1)])

    def test_published_catalogs_preserve_retail_rows_and_distinct_forever_chain(self):
        with tempfile.TemporaryDirectory() as directory:
            data = Path(directory)
            (data / "cache").mkdir()
            with (
                closing(
                    sqlite3.connect(data / "cache/creature_display.sqlite")
                ) as conn,
                conn,
            ):
                conn.execute(
                    "create table creature_displays(display_id integer primary key, model_fdid integer, a integer, b integer, c integer, scale integer)"
                )
                conn.execute(
                    "insert into creature_displays values(10,1011653,11,12,13,1250)"
                )
            importer.npc.publish_display_rows(
                data, self.tables(), {10, 136968, 139694}, {10}
            )
            with (
                closing(
                    sqlite3.connect(data / "cache/creature_display.sqlite")
                ) as conn,
                conn,
            ):
                self.assertEqual(
                    conn.execute(
                        "select * from creature_displays where display_id=10"
                    ).fetchone(),
                    (10, 1011653, 11, 12, 13, 1250),
                )
                self.assertEqual(
                    conn.execute(
                        "select model_fdid from creature_displays where display_id=136968"
                    ).fetchone(),
                    (7478494,),
                )
            rows = importer.npc.npc_appearance_rows(
                self.tables(), {136968}, {7478494: "skybornefemale_hd.m2"}
            )
            from scripts import import_npc_appearance

            import_npc_appearance.write_database(
                data / "cache/npc_appearance.sqlite",
                ([(10, 1, 0, 1, 123)], [(10, 2)], [], [(10, 1)]),
            )
            importer.npc.publish_appearance_rows(data, rows)
            importer.npc.publish_appearance_rows(data, rows)
            with closing(sqlite3.connect(data / "cache/npc_appearance.sqlite")) as conn:
                self.assertEqual(
                    conn.execute(
                        "select * from appearances where display_id=10"
                    ).fetchone(),
                    (10, 1, 0, 1, 123),
                )
                self.assertEqual(
                    conn.execute(
                        "select * from appearances where display_id=136968"
                    ).fetchone(),
                    (136968, 95, 1, 1, 801),
                )
                self.assertEqual(
                    conn.execute(
                        "select count(*) from choices where display_id=136968"
                    ).fetchone(),
                    (1,),
                )

    def test_asset_closure_reports_missing_child_not_just_available_parent(self):
        result = importer.npc.summarize_asset_closures(
            {136968: {(1, "m2")}},
            {(1, "m2"): {(2, "skin"), (3, "blp")}},
            {(1, "m2"), (2, "skin"), (3, "blp")},
            {(3, "blp")},
        )
        self.assertEqual(
            result[136968],
            {
                "resolved": 2,
                "failed": 1,
                "assets": ["1.m2", "2.skin", "3.blp"],
                "missing": ["3.blp"],
            },
        )

    def test_priority_closure_finishes_before_deferred_displays_even_with_shared_children(
        self,
    ):
        from unittest.mock import patch

        def chunk(tag, payload):
            return tag + struct.pack("<I", len(payload)) + payload

        tables = {
            name: []
            for name in (
                "ChrCustomizationOption",
                "ChrCustomizationChoice",
                "ChrCustomizationElement",
                "ChrCustomizationMaterial",
                "TextureFileData",
                "ChrCustomizationSkinnedModel",
                "Map",
                "Light",
                "LightParams",
                "LightSkybox",
                "ChrRaces",
                "CreatureDisplayInfo",
                "CreatureDisplayInfoExtra",
                "CreatureModelData",
            )
        }
        with tempfile.TemporaryDirectory() as directory:
            data = Path(directory)
            staging = data / "staging"
            staging.mkdir()
            (data / "db2/active").mkdir(parents=True)
            (data / "db2" / importer.BUILD).mkdir(parents=True)
            (data / "db2/active/Map.csv").write_text("ID\n0\n")
            write_retail_csv_routes(data)
            for name, raw in {
                "9101.m2": chunk(b"MD21", b"")
                + chunk(b"TXID", struct.pack("<I", 8200220)),
                "8200220.blp": b"BLP2",
                "8199012.blp": b"BLP2",
                "9001.m2": chunk(b"MD21", b"")
                + chunk(b"SFID", struct.pack("<I", 9002)),
                "9002.skin": b"SKIN",
            }.items():
                (staging / name).write_bytes(raw)
            with closing(sqlite3.connect(data / "resolution.sqlite")) as conn, conn:
                conn.execute("create table resolution(fdid integer, content_key blob)")
                conn.executemany(
                    "insert into resolution values (?, ?)",
                    [
                        (int(path.stem), hashlib.md5(path.read_bytes()).digest())
                        for path in staging.iterdir()
                    ],
                )
            with (
                patch.object(importer, "CACHE", data),
                patch.object(importer, "PROBE_DIRECTORY", data / "probes"),
            ):
                self.assertEqual(
                    importer.import_assets(
                        data,
                        staging,
                        tables,
                        {1: {(9101, "m2")}, 2: {(9001, "m2")}},
                        {1},
                    ),
                    [],
                )
            self.assertEqual((data / "models/900100.skin").read_bytes(), b"SKIN")

    def test_cached_model_must_match_forever_content_key_not_just_magic(self):
        raw = b"MD21" + bytes(4)
        importer.validate_magic(raw, "m2", hashlib.md5(raw).hexdigest())
        with self.assertRaisesRegex(ValueError, "content.key"):
            importer.validate_magic(raw, "m2", "0" * 32)

    def test_probe_reuse_never_accepts_wrong_current_root_identity(self):
        with tempfile.TemporaryDirectory() as directory:
            directory = Path(directory)
            probe, staging = directory / "probe", directory / "staging"
            probe.mkdir()
            staging.mkdir()
            (probe / "7478494.dat").write_bytes(b"MD21")
            with closing(sqlite3.connect(":memory:")) as connection, connection:
                connection.execute(
                    "create table resolution(fdid integer, content_key blob)"
                )
                connection.execute(
                    "insert into resolution values (?, ?)",
                    (7478494, hashlib.md5(b"MD21").digest()),
                )
                importer.stage_verified_probes(probe, staging, {7478494}, connection)
                self.assertEqual((staging / "7478494.dat").read_bytes(), b"MD21")
                (probe / "7478494.dat").write_bytes(b"wrong")
                with self.assertRaisesRegex(ValueError, "content key mismatch"):
                    importer.stage_verified_probes(
                        probe, staging, {7478494}, connection
                    )

    def test_encrypted_record_ids_are_reported_not_reconstructed(self):
        raw = bytearray(308)
        struct.pack_into("<I", raw, 144, 4)
        struct.pack_into("<I", raw, 200, 2)
        struct.pack_into("<Q8I", raw, 204, 0, 300, 1, 0, 304, 0, 0, 0, 0)
        struct.pack_into("<Q8I", raw, 244, 123, 304, 1, 0, 308, 0, 0, 0, 0)
        struct.pack_into("<2I", raw, 284, 1, 12345)
        available = {"000000000000007B"}
        self.assertEqual(importer.encrypted_record_ids(raw, available_keys=available), [])
        self.assertEqual(importer.unavailable_section_key_ids(raw, available), [])
        struct.pack_into("<I", raw, 304, 101)
        self.assertEqual(importer.encrypted_record_ids(raw, available_keys=set()), [12345])
        self.assertEqual(importer.unavailable_section_key_ids(raw, set()), ["000000000000007B"])


if __name__ == "__main__":
    unittest.main()
