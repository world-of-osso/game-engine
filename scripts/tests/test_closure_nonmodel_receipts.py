"""Actual flat bytes and exported DB2 receipt qualification; no CASC/network."""

import hashlib
import io
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
from asset_closure import write_manifest
from closure_receipts import ReceiptClosure
from closure_seeds import Catalogs, seed_icons, seed_runtime_fonts, seed_runtime_sky
from test_asset_closure import chunk, model, wdt_fixture


class NonModelReceiptTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.data = Path(self.temporary.name)
        self.ledger = []

    def put(self, relative, raw):
        path = self.data / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(raw)
        if relative == 'db2/fixture/receipt.json':
            from db2_route_fixture import route_fixture_table
            document = json.loads(raw)
            for name in document['tables']:
                route_fixture_table(self.data, path.parent / f'{name}.csv', path,
                                    document['identity']['product'])
        return path

    def graph(self, product="wow"):
        graph = ReceiptClosure(self.data, {}, product, "fixture")
        graph.seeds = {}
        return graph

    def receipt(self, relative, fdid, kind, raw, product="wow", build="12.1.5.70448"):
        row = {
            "actual_build": build,
            "build_config": "a" * 32,
            "content_key": hashlib.md5(raw).hexdigest(),
            "disposition": "verified_existing",
            "encoding_key": "b" * 32,
            "fdid": fdid,
            "path": relative,
            "product": product,
            "sha256": hashlib.sha256(raw).hexdigest(),
            "size": len(raw),
            "type": kind,
        }
        self.ledger.append(row)
        self.put(
            "provenance/closure-extract.jsonl",
            ("\n".join(json.dumps(value) for value in self.ledger) + "\n").encode(),
        )
        return row

    def flat_texture_graph(self, raw=b"BLP2legacy"):
        material = bytearray(64)
        struct.pack_into("<I", material, 12, 12)
        self.put("models/20.wmo", chunk("MOMT", material, True))
        self.put("textures/12.blp", raw)
        graph = self.graph()
        graph.add(20, "wmo", "native WMO")
        return graph

    def table_receipt(self, raw, *, product="wow", unreadable=0):
        self.put("db2/fixture/Map.csv", raw)
        document = {
            "identity": {
                "product": product,
                "build": "12.1.5.70448",
                "build_key": "a" * 32,
            },
            "tables": {
                "Map": {
                    "fdid": 1349477,
                    "content_authenticated": True,
                    "csv_sha256": hashlib.sha256(raw).hexdigest(),
                    "unreadable_records": unreadable,
                    "rows": 1,
                }
            },
        }
        self.put("db2/fixture/receipt.json", json.dumps(document).encode())
        return document

    def test_streamed_manifest_matches_materialized_bytes_and_receipt_results(self):
        self.receipt("textures/12.blp", 12, "blp", b"BLP2legacy")
        self.receipt("models/20.wmo", 20, "wmo", b"wrong recorded bytes")

        def seeded_graph():
            graph = self.flat_texture_graph()
            graph.add(22, "wdt", "Missing WDT — authored map")
            graph.add(20, "m2", "same FDID, other product", product="wow_classic_beta")
            graph.resolve("resolved_fixture", 20, "resolved", "WMO material")
            graph.resolve("resolved_fixture", 12, "resolved", "Texture receipt")
            return graph

        expected = seeded_graph().run()
        result = seeded_graph().run(stream=True)
        output = io.StringIO()
        write_manifest(output, result)
        self.assertEqual(output.getvalue(), json.dumps(expected, indent=2, sort_keys=True) + "\n")
        rows = {(row["requested_product"], row["type"]): row for row in expected["assets"]}
        self.assertEqual(rows["wow", "blp"]["identity_status"], "verified_receipt")
        self.assertEqual(rows["wow", "wmo"]["identity_status"], "unverified")
        self.assertFalse(rows["wow_classic_beta", "m2"]["present"])
        self.assertEqual(expected["summary"]["missing"], 2)
        self.assertEqual([row["fdid"] for row in expected["resolved"]], [12, 20])
        self.assertTrue(any(row["code"] == "file_receipt_mismatch" for row in expected["unresolved"]))

    def test_streamed_empty_asset_array_keeps_the_json_format(self):
        output = io.StringIO()
        write_manifest(output, self.graph().run(stream=True))
        self.assertEqual(output.getvalue(), json.dumps(self.graph().run(), indent=2, sort_keys=True) + "\n")

    def test_login_art_never_substitutes_numeric_path_for_named_runtime_file(self):
        from closure_seeds import LOGIN_BLP_PATHS, LOGIN_CUSTOM_ART, seed_runtime_login_art

        for fdid, relative in LOGIN_BLP_PATHS.items():
            raw = f"BLP2{fdid}".encode()
            self.put(relative, raw)
            self.receipt(relative, fdid, "blp", raw)
        for relative in LOGIN_CUSTOM_ART:
            self.put(relative, b"custom texture artifact")
        raw = b"BLP2131907"
        self.put("textures/131907.blp", raw)
        self.receipt("textures/131907.blp", 131907, "blp", raw)
        graph = self.graph(product="wow_classic_beta")
        seed_runtime_login_art(graph)
        graph.add_flat(131907, "blp", "independent numeric request")
        result = graph.run()
        named = {row["locations"][0]: row for row in result["assets"]}
        for fdid, relative in LOGIN_BLP_PATHS.items():
            self.assertEqual(named[relative]["fdid"], fdid)
            self.assertEqual(named[relative]["identity_status"], "verified_receipt")
            self.assertEqual(named[relative]["requested_product"], "wow")
            self.assertEqual(named[relative]["locations"], [relative])
        self.assertEqual(named["textures/131907.blp"]["requested_product"], "wow_classic_beta")
        for relative in LOGIN_CUSTOM_ART:
            self.assertIn(relative, {entry["path"] for entry in result["inputs"]})
        missing_path = LOGIN_BLP_PATHS[131907]
        (self.data / missing_path).unlink()
        (self.data / LOGIN_CUSTOM_ART[0]).unlink()
        graph = self.graph()
        seed_runtime_login_art(graph)
        graph.add_flat(131907, "blp", "independent numeric request")
        result = graph.run()
        rows = {row["locations"][0]: row for row in result["assets"]}
        self.assertFalse(rows[missing_path]["present"])
        self.assertEqual(rows[missing_path]["identity_status"], "unverified")
        self.assertTrue(rows["textures/131907.blp"]["present"])
        self.assertEqual(rows["textures/131907.blp"]["identity_status"], "verified_receipt")
        self.assertIn(
            ("missing_generated_ui_art", LOGIN_CUSTOM_ART[0]),
            {(row["code"], row["reason"]) for row in result["unresolved"]},
        )

    def test_flat_adt_wmo_wdt_keep_exact_paths_and_historical_receipt_identity(self):
        for fdid, kind, directory, version in [
            (10, "adt", "terrain", 18),
            (20, "wmo", "models", 17),
            (30, "wdt", "terrain", 18),
        ]:
            with self.subTest(kind=kind):
                raw = wdt_fixture() if kind == "wdt" else chunk("MVER", struct.pack("<I", version), True)
                relative = f"{directory}/{fdid}.{kind}"
                self.put(relative, raw)
                receipt = self.receipt(relative, fdid, kind, raw, build="12.1.0.69933")
                graph = self.graph()
                graph.add(fdid, kind, "native structural root")
                result = graph.run()
                asset = result["assets"][0]
                self.assertEqual(asset["identity_status"], "verified_receipt")
                self.assertEqual(asset["actual_build"], "12.1.0.69933")
                self.assertEqual(asset["verified_builds"], ["12.1.0.69933"])
                self.assertEqual(
                    asset["file_receipt_build_keys"], [receipt["build_config"]]
                )
                self.assertEqual(asset["source_product"], "wow")
                self.assertEqual(asset["present_files"][0]["path"], relative)
                self.assertFalse(asset["receipt_selected"])
                self.assertEqual(result["summary"]["unverified_identity"], 0)

    def test_structural_receipts_refuse_wrong_identity_path_and_payload(self):
        for fdid, kind, directory in [
            (10, "adt", "terrain"), (20, "wmo", "models"), (30, "wdt", "terrain")
        ]:
            for field, value in [
                ("product", "wow_classic_beta"),
                ("fdid", 999),
                ("type", "wmo" if kind == "adt" else "adt"),
                ("path", f"products/wow/{'a' * 32}/{directory}/{fdid}.{kind}"),
                ("size", 999),
                ("sha256", "c" * 64),
                ("content_key", "c" * 32),
                ("build_config", "not-a-build-key"),
                ("disposition", "unverified"),
            ]:
                with self.subTest(kind=kind, field=field):
                    raw = wdt_fixture() if kind == "wdt" else chunk("MVER", struct.pack("<I", 18), True)
                    relative = f"{directory}/{fdid}.{kind}"
                    self.put(relative, raw)
                    self.ledger = []
                    row = self.receipt(relative, fdid, kind, raw)
                    row[field] = value
                    self.put(
                        "provenance/closure-extract.jsonl",
                        (json.dumps(row) + "\n").encode(),
                    )
                    graph = self.graph()
                    graph.add(fdid, kind, "native structural root")
                    result = graph.run()
                    self.assertEqual(
                        result["assets"][0]["identity_status"], "unverified"
                    )

    def test_generic_structural_eligibility_does_not_admit_other_flat_families(self):
        for kind in ["skin", "skel", "anim", "bone", "phys"]:
            with self.subTest(kind=kind):
                raw = chunk("MVER", struct.pack("<I", 18), True)
                relative = f"models/30.{kind}"
                self.put(relative, raw)
                self.receipt(relative, 30, kind, raw)
                graph = self.graph()
                graph.add_flat(30, kind, "outside approved structural families")
                asset = graph.run()["assets"][0]
                self.assertEqual(asset["identity_status"], "unverified")

    def test_native_shared_stars_only_use_flat_primary_skin_and_retail_receipts(self):
        for path, fdid, kind, raw in [
            ("models/130629.m2", 130629, "m2", model(chunk("SFID", struct.pack("<I", 42)))),
            ("models/42.skin", 42, "skin", b"SKINfixture"),
            ("textures/186220.blp", 186220, "blp", b"BLP2sun"),
            ("textures/4629581.blp", 4629581, "blp", b"BLP2moon1"),
            ("textures/4629582.blp", 4629582, "blp", b"BLP2moon2"),
        ]:
            self.put(path, raw)
            self.receipt(path, fdid, kind, raw)
        graph = self.graph("wow_classic_beta")
        seed_runtime_sky(graph)
        result = graph.run()
        self.assertEqual(result["summary"]["missing"], 0)
        self.assertEqual(result["summary"]["unverified_identity"], 0)
        self.assertTrue(all(row["source_product"] == "wow" for row in result["assets"]))
        skin = self.data / "models/42.skin"
        skin.rename(self.data / "models/13062900.skin")
        graph = self.graph()
        seed_runtime_sky(graph)
        asset = next(row for row in graph.run()["assets"] if row["fdid"] == 42)
        self.assertFalse(asset["present"])
        self.assertEqual(asset["locations"], ["models/42.skin"])

    def test_generic_receipt_cannot_replace_required_model_owner(self):
        raw = b"MD20model"
        self.put("models/40.m2", raw)
        self.receipt("models/40.m2", 40, "m2", raw)
        graph = self.graph()
        graph.add(40, "m2", "receipt-selected native model")
        result = graph.run()
        self.assertFalse(result["assets"][0]["present"])
        self.assertEqual(result["assets"][0]["identity_status"], "unverified")
        self.assertTrue(
            any(row["code"] == "missing_asset_receipt" for row in result["unresolved"])
        )

    def test_flat_texture_qualifies_only_its_actual_legacy_path_bytes(self):
        raw = b"BLP2legacy"
        graph = self.flat_texture_graph(raw)
        self.receipt("textures/12.blp", 12, "blp", raw)
        texture = next(row for row in graph.run()["assets"] if row["type"] == "blp")
        self.assertEqual(texture["identity_status"], "verified_receipt")
        self.assertEqual(texture["actual_build"], "12.1.5.70448")
        self.assertEqual(texture["present_files"][0]["path"], "textures/12.blp")
        self.assertFalse(texture["receipt_selected"])

    def test_flat_sound_uses_sound_receipts_without_a_model_index(self):
        raw = b"OggSactualsound"
        self.put("sounds/30.ogg", raw)
        self.receipt("sounds/30.ogg", 30, "ogg", raw)
        graph = self.graph()
        graph.add(30, "ogg", "authored SoundKit")
        sound = graph.run()["assets"][0]
        self.assertEqual(sound["identity_status"], "verified_receipt")
        self.assertEqual(sound["source_product"], "wow")
        self.assertFalse((self.data / "cache/model-asset-index.json").exists())

    def test_wowf_sound_receipt_uses_its_actual_build_without_widening_model_scope(self):
        raw = b"OggSForeverSoundKit809"
        self.put("sounds/ui/6698545.ogg", raw)
        self.receipt(
            "sounds/ui/6698545.ogg",
            6698545,
            "ogg",
            raw,
            product="wowf",
            build="1.60.1.70938",
        )
        graph = self.graph("wowf")
        graph.add(
            6698545,
            "ogg",
            "Forever SoundKit 809",
            alias="sounds/ui/6698545.ogg",
        )
        sound = graph.run()["assets"][0]
        self.assertEqual(sound["identity_status"], "verified_receipt")
        self.assertEqual(sound["source_product"], "wowf")
        self.assertEqual(sound["actual_build"], "1.60.1.70938")
        self.assertEqual(sound["file_receipt_build_keys"], ["a" * 32])
        self.assertEqual(sound["present_files"][0]["path"], "sounds/ui/6698545.ogg")

        with self.assertRaisesRegex(ValueError, "Unsupported requested product wowf"):
            self.graph("wowf").add(42, "m2", "not a flat sound")

    def test_runtime_fonts_require_exact_native_paths_and_source_receipts(self):
        fonts = {
            615958: "fonts/ARIALN.ttf",
            615960: "fonts/FRIZQT__.TTF",
            615962: "fonts/MORPHEUS.TTF",
        }
        for fdid, path in fonts.items():
            raw = b"\x00\x01\x00\x00fixture font " + str(fdid).encode()
            self.put(path, raw)
            self.receipt(path, fdid, "ttf", raw)
        graph = self.graph("wow_classic_beta")
        seed_runtime_fonts(graph)
        result = graph.run()
        self.assertEqual(result["summary"]["missing"], 0)
        self.assertEqual(result["summary"]["unverified_identity"], 0)
        self.assertEqual(
            {row["fdid"]: row["present_files"][0]["path"] for row in result["assets"]},
            fonts,
        )
        self.assertTrue(all(row["source_product"] == "wow" for row in result["assets"]))
        bundle = self.data / "bundle"
        for row in result["inputs"] + [
            file for asset in result["assets"] for file in asset["present_files"]
        ]:
            source = self.data / row["path"]
            target = bundle / row["path"]
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(source.read_bytes())
        restored = ReceiptClosure(bundle, {}, "wow", "fixture")
        seed_runtime_fonts(restored)
        self.assertEqual(restored.run()["summary"], result["summary"])

        friz = fonts[615960]
        raw = (self.data / friz).read_bytes()
        (self.data / friz).unlink()
        self.put("models/615960.ttf", raw)
        missing = self.graph()
        seed_runtime_fonts(missing)
        font = next(row for row in missing.run()["assets"] if row["fdid"] == 615960)
        self.assertFalse(font["present"])
        self.assertEqual(font["locations"], [friz])

        self.put(friz, raw)
        for field, wrong in [
            ("product", "wow_classic_beta"),
            ("fdid", 42),
            ("path", "models/615960.ttf"),
            ("content_key", "f" * 32),
        ]:
            with self.subTest(field=field):
                original = next(row for row in self.ledger if row["fdid"] == 615960)
                changed = [
                    {**row, field: wrong} if row is original else row
                    for row in self.ledger
                ]
                self.put(
                    "provenance/closure-extract.jsonl",
                    ("\n".join(map(json.dumps, changed)) + "\n").encode(),
                )
                audit = self.graph()
                seed_runtime_fonts(audit)
                font = next(row for row in audit.run()["assets"] if row["fdid"] == 615960)
                self.assertEqual(font["identity_status"], "unverified")

    def test_other_product_sound_receipt_cannot_authenticate_same_flat_bytes(self):
        raw = b"OggSsamebytes"
        self.put("sounds/30.ogg", raw)
        self.receipt("sounds/30.ogg", 30, "ogg", raw, product="wow_classic_beta")
        graph = self.graph()
        graph.add(30, "ogg", "Retail SoundKit")
        result = graph.run()
        self.assertEqual(result["assets"][0]["identity_status"], "unverified")
        self.assertTrue(
            any(
                issue["code"] == "missing_file_receipt"
                for issue in result["unresolved"]
            )
        )

    def test_sound_payload_content_key_mismatch_remains_a_gap(self):
        raw = b"OggSactualsound"
        self.put("sounds/30.ogg", raw)
        self.receipt("sounds/30.ogg", 30, "ogg", raw)
        self.ledger[0]["content_key"] = "c" * 32
        self.put(
            "provenance/closure-extract.jsonl",
            (json.dumps(self.ledger[0]) + "\n").encode(),
        )
        graph = self.graph()
        graph.add(30, "ogg", "authored SoundKit")
        result = graph.run()
        self.assertEqual(result["assets"][0]["identity_status"], "unverified")
        self.assertTrue(
            any(
                issue["code"] == "file_receipt_mismatch"
                for issue in result["unresolved"]
            )
        )

    def test_historical_ledger_rows_do_not_override_matching_actual_bytes(self):
        raw = b"BLP2legacy"
        graph = self.flat_texture_graph(raw)
        self.receipt("textures/12.blp", 12, "blp", raw, build="12.1.0.69933")
        self.receipt(
            "textures/12.blp", 12, "blp", b"BLP2different", build="12.1.5.70448"
        )
        texture = next(row for row in graph.run()["assets"] if row["type"] == "blp")
        self.assertEqual(texture["identity_status"], "verified_receipt")
        self.assertEqual(texture["actual_build"], "12.1.0.69933")

    def test_hash_only_icon_inventory_never_authenticates_product_origin(self):
        raw = b"BLP2legacy"
        graph = self.flat_texture_graph(raw)
        self.put(
            "cache/ui-icon-provenance.json",
            json.dumps(
                {
                    "icons": [
                        {
                            "fdid": 12,
                            "bytes": len(raw),
                            "sha256": hashlib.sha256(raw).hexdigest(),
                        }
                    ]
                }
            ).encode(),
        )
        result = graph.run()
        texture = next(row for row in result["assets"] if row["type"] == "blp")
        self.assertEqual(texture["identity_status"], "unverified")
        self.assertTrue(
            any(
                issue["code"] == "missing_file_receipt"
                for issue in result["unresolved"]
            )
        )

    def test_spell_icons_audit_native_flat_paths_not_model_index_paths(self):
        raw = b"ID,SpellID,DifficultyID,SpellIconFileDataID,ActiveIconFileDataID\n1,100,0,12,0\n"
        self.put("db2/fixture/SpellMisc.csv", raw)
        self.put(
            "db2/fixture/receipt.json",
            json.dumps(
                {
                    "identity": {
                        "product": "wow",
                        "build": "12.1.5.70448",
                        "build_key": "a" * 32,
                    },
                    "tables": {
                        "SpellMisc": {
                            "fdid": 42,
                            "content_authenticated": True,
                            "csv_sha256": hashlib.sha256(raw).hexdigest(),
                            "unreadable_records": 0,
                        }
                    },
                }
            ).encode(),
        )
        icon = b"BLP2icon"
        self.put("textures/12.blp", icon)
        self.receipt("textures/12.blp", 12, "blp", icon)
        graph = self.graph()
        seed_icons(graph, Catalogs(graph), [100])
        asset = graph.run()["assets"][0]
        self.assertTrue(asset["present"])
        self.assertFalse(asset["receipt_selected"])
        self.assertEqual(asset["identity_status"], "verified_receipt")

    def test_malformed_generic_build_key_cannot_authenticate_flat_bytes(self):
        raw = b"OggSactualsound"
        self.put("sounds/30.ogg", raw)
        row = self.receipt("sounds/30.ogg", 30, "ogg", raw)
        row["build_config"] = "not-a-build-key"
        self.put("provenance/closure-extract.jsonl", (json.dumps(row) + "\n").encode())
        graph = self.graph()
        graph.add(30, "ogg", "authored SoundKit")
        result = graph.run()
        self.assertEqual(result["assets"][0]["identity_status"], "unverified")
        self.assertTrue(
            any(
                issue["code"] == "file_receipt_mismatch"
                for issue in result["unresolved"]
            )
        )

    def test_malformed_db2_build_key_cannot_authenticate_export(self):
        document = self.table_receipt(b"ID,Directory\n1,azeroth\n")
        document["identity"]["build_key"] = "not-a-build-key"
        self.put("db2/fixture/receipt.json", json.dumps(document).encode())
        graph = self.graph()
        self.assertEqual(Catalogs(graph).rows("Map"), [])
        self.assertTrue(
            any(code == "metadata_receipt_mismatch" for code, _, _ in graph.unresolved)
        )

    def test_db2_without_export_receipt_is_not_silently_used(self):
        self.put("db2/fixture/Map.csv", b"ID,Directory\n1,azeroth\n")
        graph = self.graph()
        self.assertEqual(Catalogs(graph).rows("Map"), [])
        self.assertTrue(
            any(code == "missing_metadata_receipt" for code, _, _ in graph.unresolved)
        )

    def test_db2_table_csv_hash_and_product_receipt_qualify_metadata(self):
        raw = b"ID,Directory,WdtFileDataID\n1,azeroth,10\n"
        self.table_receipt(raw)
        graph = self.graph()
        self.assertEqual(Catalogs(graph).rows("Map")[0]["ID"], "1")
        entry = graph.inputs["db2/fixture/Map.csv"]
        self.assertEqual(entry["identity_status"], "verified_export")
        self.assertEqual(entry["actual_build"], "12.1.5.70448")
        self.assertEqual(entry["source_product"], "wow")

    def test_changed_db2_csv_is_not_parsed_as_the_receipted_table(self):
        self.table_receipt(b"ID,Directory\n1,azeroth\n")
        self.put("db2/fixture/Map.csv", b"ID,Directory\n9,changed\n")
        graph = self.graph()
        self.assertEqual(Catalogs(graph).rows("Map"), [])
        self.assertTrue(
            any(code == "metadata_receipt_mismatch" for code, _, _ in graph.unresolved)
        )

    def test_wrong_product_db2_receipt_is_not_a_source_fallback(self):
        self.table_receipt(b"ID,Directory\n1,azeroth\n", product="wow_classic_beta")
        graph = self.graph()
        self.assertEqual(Catalogs(graph).rows("Map"), [])
        self.assertTrue(
            any(code == "metadata_product_mismatch" for code, _, _ in graph.unresolved)
        )

    def test_unreadable_db2_records_keep_partial_export_unresolved(self):
        self.table_receipt(b"ID,Directory\n1,azeroth\n", unreadable=3)
        graph = self.graph()
        self.assertEqual(len(Catalogs(graph).rows("Map")), 1)
        self.assertTrue(
            any(
                code == "metadata_unreadable_records" for code, _, _ in graph.unresolved
            )
        )
        self.assertEqual(
            graph.inputs["db2/fixture/Map.csv"]["identity_status"],
            "authenticated_partial_export",
        )


if __name__ == "__main__":
    unittest.main()
