"""Player body/customization source overlay; no install, renderer or extraction."""

from contextlib import closing
import hashlib
import json
from pathlib import Path
import sqlite3
import sys
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
from asset_closure import RawByteGraph
from closure_receipts import ReceiptClosure
from closure_nonmodel_receipts import (
    ITEM_MATERIAL_TABLE, MATERIAL_IDENTITY, MODEL_MATERIAL_TABLE, MODEL_TABLE,
    TEXTURE_FIELDS, TEXTURE_RAW, TEXTURE_RECEIPT, selected_tuple_hash,
)
from closure_seeds import LOGIN_BLP_PATHS, seed_catalogs
from test_asset_closure import chunk, ints, model
from test_closure_texture_rows import texture_db2
from test_closure_residual_rows import fixed_source, write_receipt
import test_closure_root_products as fixtures

CUSTOMIZATION_SCHEMA = """
CREATE TABLE options(id,chr_model_id,order_index,requirement_id);
CREATE TABLE choices(id,option_id,order_index,requirement_id,visibility_requirement_id);
CREATE TABLE elements(choice_id,related_choice_id,material_id,skinned_model_id,has_unsupported_effects);
CREATE TABLE materials(id,material_resources_id);
CREATE TABLE texture_fdids(material_resources_id,file_data_id);
CREATE TABLE skinned_models(id,collection_fdid);
"""


def player_assets(result):
    return [
        row for row in result["assets"]
        if row["type"] != "ttf"
        and not set(row["locations"]).intersection(LOGIN_BLP_PATHS.values())
    ]


class PlayerSourceTests(unittest.TestCase):
    def setUp(self):
        self.files = fixtures.RootProductTests()
        self.files.setUp()
        self.addCleanup(self.files.doCleanups)
        self.data = self.files.data
        self.config = dict(self.files.config, metadata_build="active", characters="all")
        self.world = self.files.empty_world()
        retail = {
            "ChrRaceXChrModel": "ID,ChrRacesID,ChrModelID,Sex\n1,1,1,0\n2,95,1,0\n3,95,1,1\n4,96,1,0\n5,96,1,1\n",
            "ChrModel": "ID,DisplayID,SkeletonFileDataID\n1,100,0\n",
            "CreatureDisplayInfo": "ID,ModelID\n100,1\n",
            "CreatureModelData": "ID,FileDataID\n1,10\n",
            "ChrCustomizationReq": "ID,ReqType,ClassMask,RaceMasks_0,RaceMasks_1\n1,1,0,0,1\n",
        }
        forever = {
            "ChrRaceXChrModel": "ID,ChrRacesID,ChrModelID,Sex\n1,95,218,0\n2,95,219,1\n3,96,218,0\n4,96,219,1\n5,1,218,0\n",
            "ChrModel": "ID,DisplayID,SkeletonFileDataID\n218,2180,0\n219,2190,0\n",
            "CreatureDisplayInfo": "ID,ModelID\n2180,218\n2190,219\n",
            "CreatureModelData": "ID,FileDataID\n218,20\n219,21\n",
            "ChrCustomizationReq": "ID,ReqType,ClassMask,RaceMasks_0,RaceMasks_1\n1,1,0,0,1\n",
        }
        for directory, tables in [("active", retail), ("forever", forever)]:
            for name, text in tables.items():
                self.files.put(f"db2/{directory}/{name}.csv", text.encode())
        self.cache(
            "cache/customization-v6.sqlite",
            CUSTOMIZATION_SCHEMA
            + """
INSERT INTO options VALUES(1,1,0,0),(8,218,0,0);
INSERT INTO choices VALUES(300,1,0,0,0),(999,8,0,0,0);
INSERT INTO elements VALUES(300,0,30,31,0),(999,0,30,31,0);
INSERT INTO materials VALUES(30,30);
INSERT INTO texture_fdids VALUES(30,30);
INSERT INTO skinned_models VALUES(31,31);
""",
        )
        self.cache(
            "db2/forever/cache/customization-v6.sqlite",
            CUSTOMIZATION_SCHEMA
            + """
INSERT INTO options VALUES(8,218,0,0),(9,219,0,0),(99,999,0,0);
INSERT INTO choices VALUES(400,8,0,1,0),(401,9,0,1,0),(499,99,0,0,0);
INSERT INTO elements VALUES(400,0,40,41,0),(401,0,40,41,0),(499,0,49,49,0);
INSERT INTO materials VALUES(40,40),(49,49);
INSERT INTO texture_fdids VALUES(40,40),(49,49);
INSERT INTO skinned_models VALUES(41,41),(49,49);
""",
        )
        # Merged NPC CDI cache is not the source for player body chains.
        self.files.cache(
            "creature_display.sqlite",
            "INSERT INTO creature_displays VALUES(100,10,0,0,0,0,'wow'),(2180,999,0,0,0,0,'wow'),(2190,999,0,0,0,0,'wow');",
        )
        for product, ids in [("wow", [10, 31]), ("wow_classic_beta", [20, 21, 41])]:
            for fdid in ids:
                self.files.publish(product, fdid, "m2", model())
        self.files.publish("wow", 30, "blp", b"BLP2retail")
        self.files.publish("wow_classic_beta", 40, "blp", b"BLP2forever")

    def cache(self, relative, sql):
        path = self.data / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        with closing(sqlite3.connect(path)) as db:
            db.executescript(sql)
            db.commit()
        return path

    def run_graph(self, characters="all"):
        graph = ReceiptClosure(self.data, {}, "wow", "active")
        seed_catalogs(graph, self.world, dict(self.config, characters=characters))
        return graph.run()

    def test_runtime_catalog_reads_both_products_for_a_single_retail_character(self):
        from closure_player_roots import record_runtime_player_catalogs

        for directory in ('active', 'forever'):
            for name in ('ChrRaces', 'ChrCustomizationReqChoice'):
                self.files.put(f'db2/{directory}/{name}.csv', b'ID,Value\n1,2\n')
        for name in ('ItemModifiedAppearance', 'ItemAppearance', 'ItemDisplayInfo',
                     'TextureFileData', 'ItemDisplayInfoMaterialRes', 'ModelFileData',
                     'HelmetGeosetData', 'ComponentTextureFileData', 'ComponentModelFileData',
                     'ItemDisplayInfoModelMatRes'):
            self.files.put(f'db2/active/{name}.csv', b'ID,Value\n1,2\n')
        for relative in ('cache/char_texture-v2.sqlite', 'db2/forever/cache/char_texture-v2.sqlite'):
            self.cache(relative, 'CREATE TABLE layouts(id); INSERT INTO layouts VALUES(103);')
        graph = ReceiptClosure(self.data, {}, 'wow', 'active')
        record_runtime_player_catalogs(graph)
        forever_body = 'db2/forever/CreatureModelData.csv'
        self.assertEqual(graph.inputs[forever_body]['source_product'], 'wow_classic_beta')
        self.assertIn('db2/active/ChrCustomizationReqChoice.csv', graph.inputs)
        helmet = 'db2/active/HelmetGeosetData.csv'
        self.assertEqual(graph.inputs[helmet]['source_product'], 'wow')
        self.assertIn('db2/active/ComponentTextureFileData.csv', graph.inputs)
        self.assertIn('db2/active/ComponentModelFileData.csv', graph.inputs)
        self.assertIn('cache/char_texture-v2.sqlite', graph.inputs)
        self.assertIn('db2/forever/cache/customization-v6.sqlite', graph.inputs)
        # Importer-only CSVs may be absent in an immutable staged player bundle.
        self.assertFalse(any(code == 'missing_metadata_file' for code, _, _ in graph.unresolved))
        (self.data / forever_body).unlink()
        (self.data / helmet).unlink()
        self.files.put('db2/HelmetGeosetData.db2', b'stale raw helmet data')
        graph = ReceiptClosure(self.data, {}, 'wow', 'active')
        record_runtime_player_catalogs(graph)
        self.assertIn(('missing_metadata_file', forever_body, None), graph.unresolved)
        self.assertIn(('missing_metadata_file', helmet, None), graph.unresolved)

    def test_all_skyborne_pairs_use_forever_body_and_customizations_only(self):
        result = self.run_graph()
        actual = {
            (row["requested_product"], row["fdid"])
            for row in player_assets(result)
        }
        self.assertEqual(
            actual,
            {
                ("wow", 10),
                ("wow", 30),
                ("wow", 31),
                ("wow_classic_beta", 20),
                ("wow_classic_beta", 21),
                ("wow_classic_beta", 40),
                ("wow_classic_beta", 41),
            },
        )
        profiles = result["seeds"]["character_sources"]
        self.assertEqual(
            {
                (row["race"], row["sex"])
                for row in profiles
                if row["product"] == "wow_classic_beta"
            },
            {(95, 0), (95, 1), (96, 0), (96, 1)},
        )
        self.assertEqual(
            next(row["model_fdid"] for row in profiles if row["race"] == 1), 10
        )
        self.assertTrue(
            all(row["present"] for row in player_assets(result))
        )

    def test_body_skeleton_comes_from_model_skid_not_unused_chrmodel_field(self):
        self.files.put("db2/active/ChrModel.csv", b"ID,DisplayID,SkeletonFileDataID\n1,100,4690413\n")
        self.files.put("db2/active/CreatureModelData.csv", b"ID,FileDataID\n1,123\n")
        self.files.publish("wow", 123, "m2", model(chunk("SKID", ints(42))))
        self.files.publish("wow", 42, "skel", chunk("SKL1", b""))
        result = self.run_graph([{"race": 1, "sex": 0, "choices": "all"}])
        rows = {(row["fdid"], row["type"]): row for row in player_assets(result)}
        self.assertTrue(rows[(123, "m2")]["present"])
        self.assertTrue(rows[(42, "skel")]["present"])
        self.assertNotIn((4690413, "skel"), rows)

    def test_missing_forever_body_mapping_never_uses_retail_placeholder(self):
        self.files.put(
            "db2/forever/ChrRaceXChrModel.csv",
            b"ID,ChrRacesID,ChrModelID,Sex\n1,1,218,0\n",
        )
        result = self.run_graph([{"race": 95, "sex": 0, "choices": "all"}])
        self.assertEqual(player_assets(result), [])
        self.assertTrue(
            any(
                issue["code"] == "missing_player_source_row"
                for issue in result["unresolved"]
            )
        )

    def test_missing_forever_customization_cache_never_reads_retail_cache(self):
        (self.data / "db2/forever/cache/customization-v6.sqlite").unlink()
        result = self.run_graph([{"race": 95, "sex": 0, "choices": "all"}])
        actual = {
            (row["requested_product"], row["fdid"])
            for row in player_assets(result)
        }
        self.assertEqual(actual, {("wow_classic_beta", 20)})
        self.assertTrue(
            any(
                issue["code"] == "missing_metadata_file"
                and "forever/cache/customization-v6.sqlite" in issue["reason"]
                for issue in result["unresolved"]
            )
        )

    def test_default_skyborne_requirements_use_authored_playable_race_bits(self):
        result = self.run_graph(
            [{"race": 95, "sex": 0, "class": 8, "choices": "default"}]
        )
        actual = {
            (row["requested_product"], row["fdid"])
            for row in player_assets(result)
        }
        self.assertEqual(
            actual,
            {
                ("wow_classic_beta", 20),
                ("wow_classic_beta", 40),
                ("wow_classic_beta", 41),
            },
        )
        self.assertEqual(
            result["seeds"]["character_sources"][0]["selected_choices"], [400]
        )

    def test_starting_loadout_source_requires_exact_selected_world_rows(self):
        self.files.put("db2/active/ChrRaces.csv", b"ID,PlayableRaceBit\n1,0\n")
        self.files.put("db2/active/CharacterLoadout.csv", b"ID,ChrClassID,Purpose,ModID,RaceMasks_0,RaceMasks_1\n1301,1,9,75,1,0\n1302,1,9,75,2,0\n")
        self.files.put("db2/active/CharacterLoadoutItem.csv", b"ID,CharacterLoadoutID,ItemID\n16593,1301,2362\n16594,1301,25\n16595,1302,6948\n")
        with closing(sqlite3.connect(self.world)) as db:
            db.executescript(
                "CREATE TABLE content_item(ID INTEGER PRIMARY KEY,DisplayInfoID);"
                "INSERT INTO content_item VALUES(2362,1),(25,2),(6948,3);"
                "CREATE TABLE character_loadout(ID INTEGER PRIMARY KEY,ChrClassID,Purpose,ModID,RaceMasks_0,RaceMasks_1);"
                "INSERT INTO character_loadout VALUES(1301,1,9,75,1,0),(1302,1,9,75,2,0);"
                "CREATE TABLE character_loadout_item(ID INTEGER PRIMARY KEY,CharacterLoadoutID,ItemID);"
                "INSERT INTO character_loadout_item VALUES(16593,1301,2362),(16594,1301,25),(16595,1302,6948);"
                "CREATE TABLE db2_row_source(table_name,row_id,build,file_data_id,layout_hash,sha256);"
                "CREATE TABLE tdb_playercreateinfo_item(race,class,itemid,amount);"
            )
            db.commit()
        config = dict(self.config, characters=[{"race": 1, "sex": 0, "class": 1, "level": 1, "choices": "default"}], items="starting")

        def audit():
            graph = ReceiptClosure(self.data, {}, "wow", "active")
            seed_catalogs(graph, self.world, config)
            return graph.run()

        verified = audit()
        self.assertTrue(any(row["code"] == "world_loadout_source_identity" and row["status"] == "verified_source_rows" for row in verified["resolved"]))
        self.assertFalse(any(row["code"] == "world_loadout_source_identity" for row in verified["unresolved"]))
        self.assertEqual(verified["seeds"]["world_selection"]["starting_loadouts"][0]["loadouts"], [(1301, 1, 9, 75, 1, 0)])
        with closing(sqlite3.connect(self.world)) as db:
            db.execute("UPDATE character_loadout_item SET ID=16596 WHERE ID=16593")
            db.commit()
        mismatched = audit()
        self.assertEqual(mismatched["seeds"]["world_selection"]["items"], verified["seeds"]["world_selection"]["items"])
        self.assertNotEqual(mismatched["seeds"]["world_selection_sha256"], verified["seeds"]["world_selection_sha256"])
        self.assertTrue(any(row["code"] == "world_loadout_source_identity" and "differ" in row["reason"] for row in mismatched["unresolved"]))
        with closing(sqlite3.connect(self.world)) as db:
            db.execute("UPDATE character_loadout_item SET ID=16593 WHERE ID=16596")
            db.execute("INSERT INTO tdb_playercreateinfo_item VALUES(1,1,6948,1)")
            db.commit()
        overridden = audit()
        self.assertTrue(any(row["code"] == "world_loadout_source_identity" and "TDB override" in row["reason"] for row in overridden["unresolved"]))
        self.assertIn({"id": 6948, "definition_source": "Retail"}, overridden["seeds"]["world_selection"]["items"])
        with closing(sqlite3.connect(self.world)) as db:
            db.execute("DELETE FROM tdb_playercreateinfo_item")
            db.commit()
        (self.data / "db2/active/CharacterLoadoutItem.csv").unlink()
        refused = audit()
        self.assertTrue(any(row["code"] == "world_loadout_source_identity" and "authenticated export unavailable" in row["reason"] for row in refused["unresolved"]))

    def test_zandalari_troll_shaman_items_follow_native_source_and_mask_rules(self):
        self.files.put(
            "db2/active/ChrRaces.csv",
            b"ID,PlayableRaceBit\n31,30\n",
        )
        self.files.put(
            "db2/active/ChrRaceXChrModel.csv",
            b"ID,ChrRacesID,ChrModelID,Sex\n"
            b"1,1,1,0\n2,95,1,0\n3,95,1,1\n"
            b"4,96,1,0\n5,96,1,1\n6,31,1,0\n",
        )
        self.files.put(
            "db2/active/ItemModifiedAppearance.csv",
            b"ID,ItemID,ItemAppearanceID\n"
            b"1,157655,2\n2,157657,3\n3,157658,4\n4,157659,5\n",
        )
        self.files.put(
            "db2/active/ItemAppearance.csv",
            b"ID,ItemDisplayInfoID\n"
            b"2,82927\n3,82929\n4,82930\n5,82931\n",
        )
        self.files.put(
            "db2/forever/items/ItemModifiedAppearance.csv",
            b"ID,ItemID,ItemAppearanceID\n1,157656,2\n",
        )
        self.files.put(
            "db2/forever/items/ItemAppearance.csv",
            b"ID,ItemDisplayInfoID\n2,82928\n",
        )
        for product_path, displays, models, textures, material_rows in [
            (
                "db2/active",
                [
                    (82927, 50, 79207),
                    (82929, 52, 0),
                    (82930, 53, 0),
                    (82931, 54, 0),
                ],
                [(464822, 50), (464824, 52), (464825, 53), (464826, 54)],
                [
                    (464900, 79207),
                    (464901, 79207),
                    (464902, 79208),
                    (464903, 79209),
                ],
                [(82927, 79208, 79209)],
            ),
            (
                "db2/forever",
                [(82928, 51, 80207)],
                [(464823, 51)],
                [
                    (465000, 80207),
                    (465001, 80207),
                    (465002, 80208),
                    (465003, 80209),
                ],
                [(82928, 80208, 80209)],
            ),
        ]:
            display_rows = "".join(
                f"{display},{model_resource},{material_resource}\n"
                for display, model_resource, material_resource in displays
            )
            model_rows = "".join(
                f"{fdid},0,0,0,0,0,0,0,0,{resource}\n" for fdid, resource in models
            )
            texture_csv = "FileDataID,UsageType,MaterialResourcesID\n" + "".join(
                f"{fdid},0,{resource}\n" for fdid, resource in textures
            )
            if product_path == "db2/forever":
                source = [[fdid, 0, resource] for fdid, resource in textures]
                # Two equal source rows share resource 80207, which is outside
                # the selected singleton-row receipt policy. Keep both in the
                # raw discovery fixture but admit only the other two resources.
                selected = [[465002, 0, 80208], [465003, 0, 80209]]
                raw = texture_db2(source)
                receipt = dict(identity=MATERIAL_IDENTITY, fdid=982459,
                               encoding_key='b' * 32, content_key=hashlib.md5(raw).hexdigest(),
                               raw_sha256=hashlib.sha256(raw).hexdigest(), layout='BD7C74C2',
                               rows=selected, rows_sha256=selected_tuple_hash(TEXTURE_FIELDS, selected))
                self.files.put(TEXTURE_RAW, raw)
                self.files.put(TEXTURE_RECEIPT, json.dumps(receipt).encode())
                model_source = [(fdid, [0, fdid, 0, 0, resource], resource) for fdid, resource in models]
                raw, _ = fixed_source(0x2AE4E788, model_source, [192, 32, 32, 32, 32], inline=1, parent_index=4)
                write_receipt(self.data, MODEL_TABLE, raw,
                              [[fdid, 0, 0, 0, 0, 0, 0, 0, 0, resource] for fdid, resource in models])
                for table, layout, source in (
                    (ITEM_MATERIAL_TABLE, 0xAA462C0E, [(i, [0, res], display) for i, (display, res, _) in enumerate(material_rows, 1)]),
                    (MODEL_MATERIAL_TABLE, 0x52510D63, [(i, [res, 2, 0], display) for i, (display, _, res) in enumerate(material_rows, 1)]),
                ):
                    raw, envelope = fixed_source(layout, source, [32] * len(source[0][1]), inline=None,
                                                 parent_index=-1, keyed=True)
                    write_receipt(self.data, table, raw, [[i, *values, parent] for i, values, parent in source], envelope)
            material_csv = "ID,ComponentSection,MaterialResourcesID,ItemDisplayInfoID\n" + "".join(
                f"{index},0,{resource},{display}\n"
                for index, (display, resource, _model_resource) in enumerate(
                    material_rows, 1
                )
            )
            model_material_csv = (
                "ID,MaterialResourcesID,TextureType,ModelIndex,ItemDisplayInfoID\n"
                + "".join(
                    f"{index},{resource},2,0,{display}\n"
                    for index, (display, _material_resource, resource) in enumerate(
                        material_rows, 1
                    )
                )
            )
            display_csv = (
                "ID,ModelResourcesID_1,ModelMaterialResourcesID_0\n"
                f"{display_rows}"
            )
            model_csv = f"FileDataID,GeoBox_0,GeoBox_1,GeoBox_2,GeoBox_3,GeoBox_4,GeoBox_5,Flags,LodCount,ModelResourcesID\n{model_rows}"
            for table, content in [
                ("ItemDisplayInfo", display_csv),
                ("ModelFileData", model_csv),
                ("TextureFileData", texture_csv),
                ("ItemDisplayInfoMaterialRes", material_csv),
                ("ItemDisplayInfoModelMatRes", model_material_csv),
            ]:
                self.files.put(f"{product_path}/{table}.csv", content.encode())
            product = (
                "wow_classic_beta"
                if product_path == "db2/forever"
                else "wow"
            )
            for fdid, _resource in textures:
                raw = f"BLP2 fixture {fdid}".encode()
                self.files.publish(product, fdid, "blp", raw)
                self.files.put(f"textures/{fdid}.blp", raw)

        with closing(sqlite3.connect(self.world)) as db:
            db.executescript(
                "CREATE TABLE content_item(ID INTEGER PRIMARY KEY,DisplayInfoID);"
                "INSERT INTO content_item VALUES"
                "(157655,82927),(157656,82928),(157657,82929),"
                "(157658,82930),(157659,82931);"
                "CREATE TABLE skyborne_content_item(ID INTEGER PRIMARY KEY);"
                "INSERT INTO skyborne_content_item VALUES(157656),(157658);"
                "CREATE TABLE character_loadout("
                "ID INTEGER PRIMARY KEY,ChrClassID,Purpose,ModID,RaceMasks_0,RaceMasks_1);"
                "INSERT INTO character_loadout VALUES"
                "(1,7,9,75,1073741824,0),(2,1,9,75,0,1),"
                "(3,7,9,75,1073741824,0),(4,7,9,75,536870912,0);"
                "CREATE TABLE character_loadout_item("
                "ID INTEGER PRIMARY KEY,CharacterLoadoutID,ItemID);"
                "INSERT INTO character_loadout_item VALUES"
                "(1,1,157655),(2,2,157656),(3,3,157658),(4,4,157659);"
                "CREATE TABLE db2_row_source("
                "table_name,row_id,build,file_data_id,layout_hash,sha256);"
                "INSERT INTO db2_row_source VALUES"
                "('character_loadout',1,'12.1.5.70448',1,'',''),"
                "('character_loadout',2,'1.60.1.70205',2,'',''),"
                "('character_loadout',3,'1.60.1.70205',3,'',''),"
                "('character_loadout',4,'12.1.5.70448',4,'','');"
                "CREATE TABLE tdb_playercreateinfo_item("
                "race,class,itemid,amount);"
                "INSERT INTO tdb_playercreateinfo_item VALUES"
                "(31,7,157657,1),(95,1,157656,-1);"
            )
        for product, fdid in [
            ("wow", 464822),
            ("wow_classic_beta", 464823),
            ("wow", 464824),
            ("wow", 464825),
            ("wow", 464826),
        ]:
            raw = model()
            self.files.publish(product, fdid, "m2", raw)
            self.files.put(f"models/{fdid}.m2", raw)

        characters = [
            {"race": 31, "sex": 0, "class": 7, "level": 1, "choices": "default"},
            {"race": 95, "sex": 0, "class": 1, "level": 1, "choices": "default"},
        ]
        config = dict(self.config, characters=characters, items="starting")

        def result_for(graph):
            seed_catalogs(graph, self.world, config)
            return graph.run()

        receipt_graph = ReceiptClosure(self.data, {}, "wow", "active")
        receipt_result = result_for(receipt_graph)
        receipt_assets = {
            (row["requested_product"], row["fdid"])
            for row in receipt_result["assets"]
        }
        self.assertIn(("wow", 464822), receipt_assets)
        self.assertIn(("wow", 464824), receipt_assets)
        self.assertIn(("wow_classic_beta", 464823), receipt_assets)
        self.assertNotIn(("wow_classic_beta", 464822), receipt_assets)
        self.assertNotIn(("wow", 464823), receipt_assets)
        self.assertNotIn(("wow", 464825), receipt_assets)
        self.assertNotIn(("wow", 464826), receipt_assets)
        expected_textures = {
            ("wow", 464900),
            ("wow", 464901),
            ("wow", 464902),
            ("wow", 464903),
            ("wow_classic_beta", 465000),
            ("wow_classic_beta", 465001),
            ("wow_classic_beta", 465002),
            ("wow_classic_beta", 465003),
        }
        unqualified_textures = {("wow_classic_beta", 465000), ("wow_classic_beta", 465001)}
        self.assertTrue(expected_textures - unqualified_textures <= receipt_assets)
        self.assertFalse(unqualified_textures & receipt_assets)
        self.assertEqual(
            {
                (item["id"], item["definition_source"])
                for item in receipt_result["seeds"]["world_selection"]["items"]
            },
            {
                (157655, "Retail"),
                (157656, "Forever70205"),
                (157657, "Retail"),
            },
        )
        candidate_graph = RawByteGraph(self.data, {}, "wow", "active")
        candidate_result = result_for(candidate_graph)
        candidate_textures = {
            (row["requested_product"], row["fdid"])
            for row in candidate_result["assets"]
            if row["type"] == "blp"
        }
        self.assertTrue(expected_textures <= candidate_textures)
        self.assertEqual(
            {
                (item["id"], item["definition_source"])
                for item in candidate_result["seeds"]["world_selection"]["items"]
            },
            {
                (157655, "Retail"),
                (157656, "Forever70205"),
                (157657, "Retail"),
            },
        )
        self.assertTrue(
            any(
                issue["code"] == "world_item_display_source_identity"
                for issue in candidate_result["unresolved"]
            )
        )


if __name__ == "__main__":
    unittest.main()
