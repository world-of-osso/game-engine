"""Native metadata-owned auditor roots; file-backed IO, no runtime/CASC."""

from contextlib import closing
import hashlib
import json
from pathlib import Path
import sqlite3
import struct
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
from closure_receipts import ReceiptClosure
from closure_nonmodel_receipts import RETAIL_ROOT_ALIASES
from db2_route_fixture import route_fixture_table
from closure_seeds import (
    Catalogs,
    seed_catalogs,
    seed_displays,
    seed_item_displays,
    seed_items,
)
from test_asset_closure import chunk, model, wdt_fixture


class RootProductTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.data = Path(self.temporary.name)
        self.documents = {}
        self.keys = {"wow": "a" * 32, "wow_classic_beta": "b" * 32}
        self.config = {
            "product": "wow",
            "metadata_build": "fixture",
            "customization_cache": "cache/customization-v6.sqlite",
            "maps": [],
            "characters": [],
            "npc_displays": "all",
            "game_objects": "all",
            "items": [],
            "spells": [],
        }
        self.cache(
            "creature_display.sqlite",
            "CREATE TABLE creature_displays(display_id,model_fdid,skin_fdid_0,skin_fdid_1,skin_fdid_2,skin_fdid_3,source_product);",
        )
        self.cache(
            "outfit_links-v6.sqlite",
            "CREATE TABLE display_info(id,model_res_0,model_res_1,model_mat_res_0,model_mat_res_1); CREATE TABLE model_to_fdid(model_resource_id,model_order,file_data_id); CREATE TABLE material_textures(material_resource_id,file_order,texture_fdid); CREATE TABLE display_materials(display_info_id,component_section,material_resource_id); CREATE TABLE asset_resource_sources(table_name,resource_id,source_product);",
        )

    def put(self, relative, raw):
        path = self.data / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(raw)
        if relative.endswith(".csv"):
            if relative.startswith("db2/1.60.1.70938/"):
                product = "wowf"
            elif relative.startswith("db2/forever/"):
                product = "wow_classic_beta"
            else:
                product = "wow"
            receipt = path.parent / "receipt.json"
            document = (
                json.loads(receipt.read_text())
                if receipt.exists()
                else {
                    "identity": {
                        "product": product,
                        "build": "12.1.5.70448" if product == 'wow' else "1.60.1.70450",
                        "build_key": self.keys.get(product, "c" * 32),
                    },
                    "tables": {},
                }
            )
            document["tables"][path.stem] = {
                "fdid": 1,
                "csv_sha256": hashlib.sha256(raw).hexdigest(),
                "content_authenticated": True,
                "unreadable_records": 0,
            }
            receipt.write_text(json.dumps(document))
            route_fixture_table(self.data, path, receipt, product)
            if relative in RETAIL_ROOT_ALIASES:
                route_fixture_table(self.data, path, self.data / 'db2/active/receipt.json', product, 'aliases')
        return path

    def cache(self, name, sql):
        path = self.data / "cache" / name
        path.parent.mkdir(parents=True, exist_ok=True)
        with closing(sqlite3.connect(path)) as db:
            db.executescript(sql)
            db.commit()
        return path

    def publish(self, product, fdid, kind, raw):
        if not (self.data / "cache/model-asset-index.json").exists():
            self.put("cache/model-asset-index.json", b'{"version":1,"assets":[]}')
        key = self.keys[product]
        folder = "textures" if kind == "blp" else "models"
        relative = f"products/{product}/{key}/{folder}/{fdid}.{kind}"
        row = {
            "product": product,
            "build_key": key,
            "build": "fixture-build",
            "fdid": fdid,
            "kind": kind,
            "path": relative,
            "bytes": len(raw),
            "sha256": hashlib.sha256(raw).hexdigest(),
            "content_key": hashlib.md5(raw).hexdigest(),
        }
        self.put(relative, raw)
        document = self.documents.setdefault(
            product, {"version": 1, "assets": [], "aliases": []}
        )
        document["assets"].append(row)
        self.put(
            f"cache/model-asset-index-{product}.json", json.dumps(document).encode()
        )

    def graph(self):
        graph = ReceiptClosure(self.data, {}, "wow", "fixture")
        graph.seeds = dict(self.config)
        return graph

    def empty_world(self):
        path = self.data / "world.db"
        with closing(sqlite3.connect(path)) as db:
            db.executescript(
                "CREATE TABLE content_creature(guid,id1,id2,id3,modelid,position_x,position_y); CREATE TABLE content_creature_template_model(CreatureDisplayID); CREATE TABLE content_gameobject_template(entry,type,displayId);"
            )
        return path

    def test_manifest_only_bundle_preserves_runtime_metadata(self):
        atlas = {
            "UiTextureAtlas": b"ID,FileDataID,AtlasWidth,AtlasHeight\n1,123,64,64\n",
            "UiTextureAtlasElement": b"ID,Name\n2,fixture-atlas\n",
            "UiTextureAtlasMember": b"ID,UiTextureAtlasID,UiTextureAtlasElementID\n3,1,2\n",
        }
        items = {
            "Item": b"ID,ClassID,SubclassID,SheatheType\n35,2,7,1\n",
            "ItemSparse": b"ID,Display_lang\n35,Fixture Sword\n",
            "ItemSubClass": b"ClassID,SubClassID,DisplayName_lang\n2,7,Swords\n",
        }
        icons = {
            "ItemAppearance": b"ID,DefaultIconFileDataID\n8,123\n",
            "ItemModifiedAppearance": b"ItemID,ItemAppearanceID,OrderIndex\n35,8,0\n",
        }
        tables = {
            **{
                f"db2/active/{name}.csv": raw
                for name, raw in {**atlas, **items}.items()
            },
            "db2/active/Emotes.csv": b"ID,AnimID\n7,66\n",
            "db2/active/NPCModelItemSlotDisplayInfo.csv": (
                b"NpcModelID,ItemSlot,ItemDisplayInfoID\n1,2,3\n"
            ),
            **{f"db2/1.60.1.70938/{name}.csv": raw for name, raw in atlas.items()},
            "db2/forever/CreatureDisplayInfo.csv": (
                b"ID,ExtendedDisplayInfoID\n100,20\n"
            ),
            "db2/forever/NPCModelItemSlotDisplayInfo.csv": (
                b"NpcModelID,ItemSlot,ItemDisplayInfoID\n20,1,60\n"
            ),
            **{
                f"db2/forever/items/{name}.csv": raw
                for name, raw in {**items, **icons}.items()
            },
            **{f"{name}.csv": raw for name, raw in icons.items()},
        }
        for name, raw in icons.items():
            self.put(f"db2/active/{name}.csv", raw)
        for relative, raw in tables.items():
            self.put(relative, raw)
        (self.data / "receipt.json").unlink()
        world = self.empty_world()
        graph = self.graph()
        seed_catalogs(graph, world, self.config)
        result = graph.run()
        inputs = {row["path"]: row for row in result["inputs"]}
        bundle = self.data / "bundle"
        for path in inputs:
            destination = bundle / path
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes((self.data / path).read_bytes())
        restored = ReceiptClosure(bundle, {}, "wow", "fixture")
        seed_catalogs(restored, world, self.config)
        self.assertEqual(restored.run()["inputs"], result["inputs"])

        for relative, raw in tables.items():
            self.assertEqual((bundle / relative).read_bytes(), raw)
            self.assertEqual(inputs[relative]["identity_status"], "verified_export")
            with self.subTest(missing=relative):
                (bundle / relative).unlink()
                missing = ReceiptClosure(bundle, {}, "wow", "fixture")
                seed_catalogs(missing, world, self.config)
                self.assertIn(
                    ("missing_metadata_file", relative),
                    {(row["code"], row["reason"]) for row in missing.run()["unresolved"]},
                )
                (bundle / relative).write_bytes(raw)
        forever_atlas = "db2/1.60.1.70938/UiTextureAtlas.csv"
        self.assertEqual(inputs[forever_atlas]["source_product"], "wowf")
        receipt = bundle / "db2/1.60.1.70938/receipt.json"
        wrong = json.loads(receipt.read_text())
        wrong["identity"]["product"] = "wow"
        receipt.write_text(json.dumps(wrong))
        mismatched = ReceiptClosure(bundle, {}, "wow", "fixture")
        seed_catalogs(mismatched, world, self.config)
        result = mismatched.run()
        self.assertEqual(
            next(row for row in result["inputs"] if row["path"] == forever_atlas)[
                "identity_status"
            ],
            "unverified",
        )
        self.assertTrue(
            any(
                row["code"] == "metadata_product_mismatch" and forever_atlas in row["reason"]
                for row in result["unresolved"]
            )
        )

    def test_runtime_game_object_and_spell_icon_roots_use_active_retail_tables(self):
        world = self.empty_world()
        with closing(sqlite3.connect(world)) as db:
            db.execute("INSERT INTO content_gameobject_template VALUES(5, 1, 7)")
            db.commit()
        for directory, model_id, icon_id in [("active", 123, 456), ("fixture", 999, 888)]:
            self.put(f"db2/{directory}/GameObjectDisplayInfo.csv", f"ID,FileDataID\n7,{model_id}\n".encode())
            self.put(f"db2/{directory}/SpellMisc.csv", f"ID,SpellID,DifficultyID,SpellIconFileDataID,ActiveIconFileDataID\n1,100,0,{icon_id},0\n".encode())
        self.publish("wow", 123, "m2", model())
        self.put("textures/456.blp", b"BLP2spell")
        config = dict(self.config, spells=[100])
        graph = self.graph()
        seed_catalogs(graph, world, config)
        result = graph.run()
        rows = {row["fdid"]: row for row in result["assets"]}
        self.assertTrue(rows[123]["present"])
        self.assertTrue(rows[456]["present"])
        self.assertNotIn(999, rows)
        self.assertNotIn(888, rows)
        inputs = {row["path"] for row in result["inputs"]}
        for name in ("GameObjectDisplayInfo", "SpellMisc"):
            self.assertIn(f"db2/active/{name}.csv", inputs)
            self.assertNotIn(f"db2/fixture/{name}.csv", inputs)
            (self.data / f"db2/active/{name}.csv").unlink()
        missing = self.graph()
        seed_catalogs(missing, world, config)
        refused = missing.run()
        self.assertFalse({123, 456, 999, 888} & {row["fdid"] for row in refused["assets"]})
        missing_files = {row["reason"] for row in refused["unresolved"] if row["code"] == "missing_metadata_file"}
        self.assertTrue({"db2/active/GameObjectDisplayInfo.csv", "db2/active/SpellMisc.csv"} <= missing_files)

    def test_all_spell_visuals_use_the_mixed_runtime_receipt_routes(self):
        world = self.empty_world()
        with closing(sqlite3.connect(world)) as db:
            db.executescript("CREATE TABLE spell_name(ID); INSERT INTO spell_name VALUES(100);")
        old = b"ID,SpellID,DifficultyID,SpellIconFileDataID\n1,100,0,888\n"
        current = b"ID,SpellID,DifficultyID,SpellIconFileDataID\n1,100,0,456\n2,100,7,457\n"
        self.put("db2/fixture/SpellMisc.csv", old)
        self.put("db2/active/SpellMisc.csv", old)
        routed = self.put("db2/70961/SpellMisc.csv", current)
        receipt = routed.parent / 'receipt.json'
        document = json.loads(receipt.read_text())
        document['identity'].update(build='12.1.5.70961', build_key='c'*32)
        receipt.write_text(json.dumps(document))
        active = self.data / 'db2/active/SpellMisc.csv'
        active.write_bytes(current)
        route_fixture_table(self.data, active, receipt, 'wow')
        graph = self.graph()
        seed_catalogs(graph, world, dict(self.config, spells='all'))
        result = graph.run()
        fdids = {row['fdid'] for row in result['assets']}
        self.assertTrue({456, 457} <= fdids)
        self.assertNotIn(888, fdids)
        source = next(row for row in result['inputs'] if row['path'] == 'db2/active/SpellMisc.csv')
        self.assertEqual(source['actual_build'], '12.1.5.70961')
        self.assertEqual(source['identity_status'], 'verified_export')
        self.assertFalse(any('SpellMisc' in issue['reason'] for issue in result['unresolved']))
        self.assertNotIn('db2/fixture/SpellMisc.csv', {row['path'] for row in result['inputs']})
        active.write_bytes(old)
        wrong = self.graph()
        seed_catalogs(wrong, world, dict(self.config, spells='all'))
        self.assertTrue(any(code == 'metadata_receipt_mismatch' and 'SpellMisc' in reason for code, reason, _ in wrong.unresolved))
        self.assertFalse({456, 457, 888} & {row['fdid'] for row in wrong.run()['assets']})

    def test_runtime_liquid_catalogs_preserve_paths_and_select_source_rows(self):
        from closure_seeds import record_runtime_terrain_and_spell_metadata
        from test_closure_wmo_liquid import root, group

        for directory, texture in [("active", 101), ("forever", 102), ("fixture", 999)]:
            tables = {
                "LiquidType": b"ID,MaterialID\n13,1\n",
                "LiquidMaterial": b"ID\n1\n",
                "LiquidObject": b"ID,LiquidTypeID\n",
                "LiquidTypeXTexture": f"ID,LiquidTypeID,FileDataID\n1,13,{texture}\n".encode(),
            }
            for name, raw in tables.items():
                self.put(f"db2/{directory}/{name}.csv", raw)
        for product in self.keys:
            self.publish(product, 20, "wmo", root(21, 0))
            self.publish(product, 21, "wmo", group(0))
        startup_tables = {
            "AnimationData": b"ID,Fallback\n1,0\n",
            "FootstepTerrainLookup": b"ID,SoundID\n1,50\n",
            "GroundEffectTexture": b"ID,TerrainType\n1,2\n",
            "GroundEffectDoodad": b"ID,ModelFileID,Flags\n20,200,1\n",
            "FactionTemplate": b"ID,Faction,Flags\n16,72,2\n",
            "SpellEffect": b"ID,SpellID,Effect\n1,100,2\n",
            "SoundKitEntry": b"ID,SoundKitID,FileDataID\n1,50,60\n",
            "SpecializationSpells": b"ID,SpecID,SpellID\n1,71,100\n",
            "SpellName": b"ID,Name_lang\n100,Charge\n",
            "SpellLevels": b"ID,SpellID,DifficultyID,SpellLevel\n1,100,0,1\n",
            "SkillLineAbility": b"ID,SkillLine,Spell\n1,26,100\n",
        }
        for name, raw in startup_tables.items():
            self.put(f"db2/active/{name}.csv", raw)
        graph = self.graph()
        record_runtime_terrain_and_spell_metadata(graph)
        for product in self.keys:
            graph.add(20, "wmo", "map liquid fixture", product=product)
        result = graph.run()
        inputs = {row["path"]: row for row in result["inputs"]}
        self.assertEqual(
            {(row["requested_product"], row["fdid"]) for row in result["assets"] if row["type"] == "blp"},
            {("wow", 101), ("wow_classic_beta", 102)},
        )
        bundle = self.data / "bundle"
        for relative in inputs:
            destination = bundle / relative
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes((self.data / relative).read_bytes())
        for directory, product in [("active", "wow"), ("forever", "wow_classic_beta")]:
            for name in tables:
                relative = f"db2/{directory}/{name}.csv"
                self.assertEqual(inputs[relative]["identity_status"], "verified_export")
                self.assertEqual(inputs[relative]["source_product"], product)
                path = bundle / relative
                raw = path.read_bytes()
                path.unlink()
                missing = ReceiptClosure(bundle, {}, "wow", "fixture")
                record_runtime_terrain_and_spell_metadata(missing)
                self.assertIn(
                    ("missing_metadata_file", relative),
                    {(row["code"], row["reason"]) for row in missing.run()["unresolved"]},
                )
                path.write_bytes(raw)
        for name, raw in startup_tables.items():
            relative = f"db2/active/{name}.csv"
            self.assertEqual(inputs[relative]["identity_status"], "verified_export")
            self.assertEqual((bundle / relative).read_bytes(), raw)
        for name in ('SpecializationSpells', 'GroundEffectDoodad', 'FactionTemplate'):
            absent = f'db2/active/{name}.csv'
            (bundle / absent).unlink()
            graph = ReceiptClosure(bundle, {}, 'wow', 'fixture')
            record_runtime_terrain_and_spell_metadata(graph)
            self.assertIn(('missing_metadata_file', absent, None), graph.unresolved)
            (bundle / absent).write_bytes(startup_tables[name])

    def test_forever_terrain_uses_retail_ground_detail_catalog_and_model_receipt(self):
        from test_asset_closure import ints

        for directory, doodad, fdid in [("active", 20, 200), ("forever", 21, 201)]:
            self.put(f"db2/{directory}/GroundEffectTexture.csv",
                     f"ID,DoodadID_0\n10,{doodad}\n".encode())
            self.put(f"db2/{directory}/GroundEffectDoodad.csv",
                     f"ID,ModelFileID\n{doodad},{fdid}\n".encode())
        self.publish("wow", 200, "m2", model(b""))
        self.publish("wow_classic_beta", 200, "m2", model(chunk("TXID", ints(400))))
        effects = chunk("MCLY", ints(0, 0, 0, 10), True)
        self.put("terrain/100.adt", chunk("MCNK", effects, True))
        graph = self.graph()
        graph.add(100, "adt", "Forever terrain", product="wow_classic_beta")
        result = graph.run()
        [asset] = [row for row in result["assets"] if row["type"] == "m2"]
        self.assertEqual((asset["requested_product"], asset["fdid"]), ("wow", 200))
        self.assertEqual(asset["present_files"][0]["path"],
                         f"products/wow/{self.keys['wow']}/models/200.m2")

    def test_npc_outfit_runtime_records_legacy_material_and_forever_overlays(self):
        from closure_seeds import record_runtime_terrain_and_spell_metadata

        material = 'ItemDisplayInfoModelMatRes.csv'
        self.put('db2/active/' + material, b'ID,Value\n1,20\n')
        self.put(material, b'ID,Value\n1,10\n')
        directories = {'active': 'wow', 'forever': 'wow_classic_beta'}
        names = ('ChrRaces', 'ComponentModelFileData', 'ComponentTextureFileData', 'HelmetGeosetData')
        for directory in directories:
            for name in names:
                self.put(f'db2/{directory}/{name}.csv', b'ID,Value\n1,2\n')
        self.put('db2/forever/ItemDisplayInfo.csv', b'ID,Value\n1,3\n')
        graph = self.graph()
        record_runtime_terrain_and_spell_metadata(graph)
        self.assertEqual(graph.inputs[material]['identity_status'], 'unverified')
        for directory, product in directories.items():
            for name in names:
                self.assertEqual(graph.inputs[f'db2/{directory}/{name}.csv']['source_product'], product)
        missing = 'db2/forever/HelmetGeosetData.csv'
        (self.data / missing).unlink()
        graph = self.graph()
        record_runtime_terrain_and_spell_metadata(graph)
        self.assertIn(('missing_metadata_file', missing, None), graph.unresolved)

    def test_generated_music_catalogs_are_exact_runtime_bundle_inputs(self):
        from closure_seeds import record_runtime_music_catalogs

        catalogs = {
            "music_zone_links.csv": b"fdid,area_id\n123,9\n",
            "music_manifest.csv": b"fdid,wow_path\n123,sound/music/forest.ogg\n",
        }
        for name, content in catalogs.items():
            self.put(name, content)
        areas = b"ID,ParentAreaID\n9,1\n"
        self.put("db2/active/AreaTable.csv", areas)
        self.put('AreaTable.csv', areas)
        graph = self.graph()
        record_runtime_music_catalogs(graph)
        inputs = {row["path"]: row for row in graph.run()["inputs"]}
        bundle = self.data / "bundle"
        bundle.mkdir()
        self.assertEqual(inputs["AreaTable.csv"]["identity_status"], "verified_export")
        self.assertEqual(inputs["AreaTable.csv"]["source_product"], "wow")
        for name, content in catalogs.items():
            entry = inputs[name]
            self.assertEqual(entry["size"], len(content))
            self.assertEqual(entry["identity_status"], "unverified_generated_artifact")
            target = bundle / name
            target.write_bytes((self.data / name).read_bytes())
            self.assertEqual(target.read_bytes(), content)
        for name in catalogs:
            target = bundle / name
            target.unlink()
            missing = ReceiptClosure(bundle, {}, "wow", "fixture")
            record_runtime_music_catalogs(missing)
            self.assertIn(
                ("missing_generated_catalog", name),
                {(row["code"], row["reason"]) for row in missing.run()["unresolved"]},
            )
            target.write_bytes(catalogs[name])
        missing = ReceiptClosure(bundle, {}, "wow", "fixture")
        record_runtime_music_catalogs(missing)
        self.assertIn(
            ("missing_metadata_file", "AreaTable.csv"),
            {(row["code"], row["reason"]) for row in missing.run()["unresolved"]},
        )

    def test_lighting_runtime_root_exports_use_active_receipt_not_other_path(self):
        from closure_seeds import record_runtime_lighting

        raw = b"ID,ContinentID\n1,0\n"
        self.put("db2/active/Light.csv", raw)
        root = self.put('Light.csv', raw)
        graph = self.graph()
        record_runtime_lighting(graph)
        result = graph.run()
        inputs = {row["path"]: row for row in result["inputs"]}
        self.assertEqual(inputs["Light.csv"]["identity_status"], "verified_export")
        self.assertEqual(inputs["Light.csv"]["export_receipt"], "db2/active/receipt.json")
        self.assertNotIn("db2/active/Light.csv", inputs)
        root.write_bytes(b"ID,ContinentID\n2,0\n")
        graph = self.graph()
        record_runtime_lighting(graph)
        result = graph.run()
        self.assertTrue(any(
            row["code"] == "metadata_receipt_mismatch" and "Light.csv" in row["reason"]
            for row in result["unresolved"]
        ))
        root.unlink()
        graph = self.graph()
        record_runtime_lighting(graph)
        self.assertTrue(any(
            row["code"] == "missing_metadata_file" and row["reason"] == "Light.csv"
            for row in graph.run()["unresolved"]
        ))

    def test_map_catalog_retail_id_and_casefolded_directory_conflicts_win(self):
        retail = b"ID,Directory,MapName_lang,WdtFileDataID\n1,retail,Retail,101\n"
        forever = b"ID,Directory,MapName_lang,WdtFileDataID\n1,replaced,ID collision,201\n2,RETAIL,Directory collision,202\n3,forever,Forever,301\n"
        self.put("db2/fixture/Map.csv", retail)
        self.put("db2/active/Map.csv", retail)
        self.put("db2/forever/Map.csv", forever)
        for wdt, adt in [(101, 501), (301, 601)]:
            self.put(
                f"terrain/{wdt}.wdt",
                wdt_fixture([0], {0: (adt, 0, 0, 0, 0, 0, 0, 0)}),
            )
            placement = bytearray(36)
            struct.pack_into("<I", placement, 0, 10)
            struct.pack_into("<H", placement, 34, 0x40)
            self.put(f"terrain/{adt}.adt", chunk("MDDF", placement, True))
        for product in self.keys:
            self.publish(product, 10, "m2", model())
        graph = self.graph()
        config = dict(self.config, maps="all")
        seed_catalogs(graph, self.empty_world(), config)
        result = graph.run()
        self.assertEqual(
            {
                (row["requested_product"], row["fdid"])
                for row in result["assets"]
                if row["type"] == "wdt"
            },
            {("wow", 101), ("wow_classic_beta", 301)},
        )
        self.assertEqual(
            {
                (row["requested_product"], row["fdid"])
                for row in result["assets"]
                if row["type"] == "m2" and row["receipt_selected"]
            },
            {("wow", 10), ("wow_classic_beta", 10)},
        )
        self.assertTrue(all(row["fdid"] not in {201, 202} for row in result["assets"]))

    def test_display_cache_source_owns_model_and_variation_textures(self):
        self.cache(
            "creature_display.sqlite",
            "INSERT INTO creature_displays VALUES(100,10,12,0,0,0,'wow_classic_beta'),(200,10,22,0,0,0,'wow');",
        )
        self.put(
            "db2/fixture/CreatureDisplayInfo.csv",
            b"ID,ModelID,TextureVariationFileDataID_0\n100,1,999\n200,1,999\n",
        )
        self.put("db2/fixture/CreatureModelData.csv", b"ID,FileDataID\n1,999\n")
        for product, texture in [("wow_classic_beta", 12), ("wow", 22)]:
            self.publish(product, 10, "m2", model())
            self.publish(product, texture, "blp", b"BLP2" + product.encode())
        graph = self.graph()
        seed_displays(graph, Catalogs(graph), [100, 200])
        result = graph.run()
        self.assertEqual(
            {(row["requested_product"], row["fdid"]) for row in result["assets"]},
            {
                ("wow", 10),
                ("wow", 22),
                ("wow_classic_beta", 10),
                ("wow_classic_beta", 12),
            },
        )
        self.assertEqual(result["summary"]["missing"], 0)

    def test_equipment_model_and_material_keep_independent_resource_sources(self):
        self.cache(
            "outfit_links-v6.sqlite",
            "INSERT INTO display_info VALUES(30,50,0,60,0); INSERT INTO model_to_fdid VALUES(50,0,10); INSERT INTO material_textures VALUES(60,0,12); INSERT INTO asset_resource_sources VALUES('display_info',30,'wow_classic_beta'),('model_to_fdid',50,'wow'),('material_textures',60,'wow_classic_beta');",
        )
        self.put(
            "db2/fixture/ItemDisplayInfo.csv",
            b"ID,ModelResourcesID_0,ModelMaterialResourcesID_0\n30,50,60\n",
        )
        self.put(
            "db2/fixture/ModelFileData.csv", b"FileDataID,ModelResourcesID\n999,50\n"
        )
        self.put(
            "db2/fixture/TextureFileData.csv",
            b"FileDataID,MaterialResourcesID\n998,60\n",
        )
        self.publish("wow", 10, "m2", model())
        self.publish("wow_classic_beta", 12, "blp", b"BLP2owned")
        graph = self.graph()
        seed_item_displays(graph, Catalogs(graph), [30])
        result = graph.run()
        self.assertEqual(
            {(row["requested_product"], row["fdid"]) for row in result["assets"]},
            {("wow", 10), ("wow_classic_beta", 12)},
        )
        self.assertEqual(result["summary"]["missing"], 0)

    def test_owned_item_without_definition_source_remains_an_explicit_gap(self):
        self.cache(
            "outfit_links-v6.sqlite",
            "INSERT INTO display_info VALUES(30,50,0,0,0); INSERT INTO model_to_fdid VALUES(50,0,10); INSERT INTO asset_resource_sources VALUES('model_to_fdid',50,'wow');",
        )
        self.put("db2/fixture/ItemDisplayInfo.csv", b"ID,ModelResourcesID_0\n30,50\n")
        self.put(
            "db2/fixture/ModelFileData.csv", b"FileDataID,ModelResourcesID\n10,50\n"
        )
        self.publish("wow", 10, "m2", model())
        with closing(sqlite3.connect(":memory:")) as world:
            world.executescript(
                "CREATE TABLE content_item(ID,DisplayInfoID); INSERT INTO content_item VALUES(1,30),(2,30);"
            )
            graph = self.graph()
            seed_items(graph, Catalogs(graph), world, [1, 2])
        result = graph.run()
        self.assertEqual(result["assets"], [])
        self.assertEqual(
            {
                issue["fdid"]
                for issue in result["unresolved"]
                if issue["code"] == "missing_item_definition_source"
            },
            {1, 2},
        )

    def test_explicit_owned_item_sources_do_not_use_borrowed_npc_resource_groups(self):
        from closure_nonmodel_receipts import MODEL_TABLE, MODEL_FIELDS
        from test_closure_residual_rows import fixed_source, write_receipt

        for source, build, product, fdid in [
            ("Retail", "active", "wow", 10),
            ("Forever70205", "forever", "wow_classic_beta", 20),
        ]:
            items = f"db2/{build}" + ("/items" if source == "Forever70205" else "")
            self.put(
                f"{items}/ItemModifiedAppearance.csv",
                b"ID,ItemID,ItemAppearanceID\n1,1,2\n",
            )
            self.put(f"{items}/ItemAppearance.csv", b"ID,ItemDisplayInfoID\n2,30\n")
            self.put(
                f"db2/{build}/ItemDisplayInfo.csv", b"ID,ModelResourcesID_0\n30,50\n"
            )
            self.put(
                f"db2/{build}/ModelFileData.csv",
                (','.join(MODEL_FIELDS) + f'\n{fdid},0,0,0,0,0,0,0,0,50\n').encode(),
            )
            if product == 'wow_classic_beta':
                raw, _ = fixed_source(0x2AE4E788, [(fdid, [0, fdid, 0, 0, 50], 50)],
                                      [192, 32, 32, 32, 32], inline=1, parent_index=4)
                write_receipt(self.data, MODEL_TABLE, raw, [[fdid, 0, 0, 0, 0, 0, 0, 0, 0, 50]])
            self.put(
                f"db2/{build}/TextureFileData.csv", b"FileDataID,MaterialResourcesID\n"
            )
            self.put(
                f"db2/{build}/ItemDisplayInfoMaterialRes.csv",
                b"ID,ItemDisplayInfoID,MaterialResourcesID\n",
            )
            self.publish(product, fdid, "m2", model())
        # Shared NPC row points elsewhere and cannot satisfy owned item source lookup.
        self.cache(
            "outfit_links-v6.sqlite",
            "INSERT INTO display_info VALUES(30,90,0,0,0); INSERT INTO model_to_fdid VALUES(90,0,999); INSERT INTO asset_resource_sources VALUES('model_to_fdid',90,'wow');",
        )
        with closing(sqlite3.connect(":memory:")) as world:
            world.execute("CREATE TABLE content_item(ID,DisplayInfoID)")
            graph = self.graph()
            seed_items(
                graph,
                Catalogs(graph),
                world,
                [
                    {"id": 1, "definition_source": "Retail"},
                    {"id": 1, "definition_source": "Forever70205"},
                ],
            )
        result = graph.run()
        self.assertEqual(
            {(row["requested_product"], row["fdid"]) for row in result["assets"]},
            {("wow", 10), ("wow_classic_beta", 20)},
        )
        self.assertEqual(result["summary"]["missing"], 0)

        world = self.empty_world()
        with closing(sqlite3.connect(world)) as db:
            db.executescript("""
                CREATE TABLE content_item(ID,DisplayInfoID,InventoryType);
                INSERT INTO content_item VALUES(1,30,13),(117,0,0),(744,0,12),(1167,0,14),(6218,0,29);
                CREATE TABLE skyborne_content_item(ID,DisplayInfoID,InventoryType);
                INSERT INTO skyborne_content_item VALUES(1,30,13),(117,0,0),(1167,0,14);
            """)
        full = self.graph()
        seed_catalogs(full, world, dict(self.config, items="all"))
        audited = full.run()
        missing_appearances = {
            issue['reason'] for issue in audited['unresolved']
            if issue['code'] == 'missing_metadata_row' and 'owned item' in issue['reason']
        }
        self.assertEqual(missing_appearances, {
            'wow owned item 1167: source-local appearance unavailable',
            'wow owned item 6218: source-local appearance unavailable',
            'wow_classic_beta owned item 1167: source-local appearance unavailable',
        })
        self.assertEqual(
            {(row["requested_product"], row["fdid"]) for row in audited["assets"] if row['type'] == 'm2'},
            {("wow", 10), ("wow_classic_beta", 20)},
        )
        self.assertFalse(any(issue['code'] == 'missing_item_definition_source' for issue in audited['unresolved']))

    def test_missing_display_source_never_guesses_from_graph_or_csv(self):
        self.cache(
            "creature_display.sqlite",
            "INSERT INTO creature_displays VALUES(100,10,0,0,0,0,NULL);",
        )
        self.put("db2/fixture/CreatureDisplayInfo.csv", b"ID,ModelID\n100,1\n")
        self.put("db2/fixture/CreatureModelData.csv", b"ID,FileDataID\n1,10\n")
        self.publish("wow", 10, "m2", model())
        graph = self.graph()
        seed_displays(graph, Catalogs(graph), [100])
        result = graph.run()
        self.assertEqual(result["assets"], [])
        self.assertTrue(
            any(
                issue["code"] == "missing_product_source"
                for issue in result["unresolved"]
            )
        )


if __name__ == "__main__":
    unittest.main()
