"""Cache provenance validation against concrete cache and source bytes."""

from contextlib import closing
import hashlib
import json
from pathlib import Path
import sqlite3
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from closure_cache_receipts import (CHAR_TEXTURE_CACHE, CHAR_TEXTURE_TABLES, CUSTOMIZATION_CACHE,
                                    CUSTOMIZATION_TABLES, record_player_cache)
from closure_receipts import ReceiptClosure
from db2_route_fixture import route_fixture_table


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


class CustomizationCacheReceiptTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.data = Path(temp.name)
        self.identity = {"product": "wow", "build": "12.1.5.70448", "build_key": "ab" * 16}
        self.export = self.data / "db2" / self.identity["build"]
        self.export.mkdir(parents=True)
        (self.export.parent / "active").symlink_to(self.export.name)
        self.sources = {}
        self.export_receipt = {"identity": self.identity, "tables": {}}
        for index, name in enumerate(CUSTOMIZATION_TABLES):
            path = self.export / (name + ".csv")
            path.write_text(f"ID,Value\n{index + 1},100\n")
            self.sources[f'db2/active/{path.name}'] = self.source(path)
            self.export_receipt["tables"][name] = {
                "csv_sha256": sha(path), "content_authenticated": True, "unreadable_records": 0,
            }
        self.write_export_receipt()
        self.cache = self.data / CUSTOMIZATION_CACHE
        self.cache.parent.mkdir()
        with closing(sqlite3.connect(self.cache)) as db:
            db.executescript("PRAGMA user_version=6; CREATE TABLE source_files(source TEXT,mtime_secs INTEGER); CREATE TABLE choices(id INTEGER); INSERT INTO choices VALUES(11);")
            db.executemany('INSERT INTO source_files VALUES(?, 5)', self.source_keys(self.sources))
            db.commit()
        self.receipt = self.cache.with_name(self.cache.name + ".receipt.json")
        self.document = {
            "version": 2, "cache_path": CUSTOMIZATION_CACHE,
            "cache_sha256": sha(self.cache), "rebuilt_cache_sha256": sha(self.cache),
            "importer_sha256": "cd" * 32, "sources": self.sources.copy(),
        }
        self.write_receipt()

    def write_receipt(self):
        self.receipt.write_text(json.dumps(self.document))

    def write_export_receipt(self):
        receipt = self.export / 'receipt.json'
        receipt.write_text(json.dumps(self.export_receipt))
        for name in self.export_receipt['tables']:
            path = self.data / 'db2/active' / f'{name}.csv'
            route_fixture_table(self.data, path, receipt, 'wow')

    def source(self, path):
        return dict(self.identity, sha256=sha(path), receipt=str((self.export / 'receipt.json').relative_to(self.data)))

    def source_keys(self, sources):
        return [(f"db2/{source['product']}/{source['build']}/{source['build_key']}/{source['sha256']}/{Path(path).name}",)
                for path, source in sources.items()]

    def audit(self):
        graph = ReceiptClosure(self.data, {}, "wow", "active")
        record_player_cache(graph, self.cache)
        return graph

    def assert_refused(self):
        graph = self.audit()
        self.assertNotEqual(graph.inputs[CUSTOMIZATION_CACHE].get("identity_status"), "verified_reproduced_cache")
        self.assertTrue(any(issue[0] == "unverified_cache_build" for issue in graph.unresolved))

    def test_exact_rebuild_receipt_tracks_all_authenticated_sources(self):
        graph = self.audit()
        self.assertEqual(graph.inputs[CUSTOMIZATION_CACHE]["identity_status"], "verified_reproduced_cache")
        self.assertEqual(graph.inputs[CUSTOMIZATION_CACHE]["actual_build"], self.identity["build"])
        self.assertTrue(set(self.sources).issubset(graph.inputs))
        self.assertIn(str(self.receipt.relative_to(self.data)), graph.inputs)

    def test_character_texture_receipt_requires_its_own_four_table_cohort(self):
        texture_sources = {}
        for name in CHAR_TEXTURE_TABLES:
            path = self.export / (name + '.csv')
            path.write_text('ID,Width,Height\n103,1024,1024\n')
            texture_sources[f'db2/active/{path.name}'] = self.source(path)
            self.export_receipt['tables'][name] = {
                'csv_sha256': sha(path), 'content_authenticated': True, 'unreadable_records': 0,
            }
        self.write_export_receipt()
        texture_cache = self.data / CHAR_TEXTURE_CACHE
        with closing(sqlite3.connect(texture_cache)) as db:
            db.executescript('CREATE TABLE source_files(source TEXT,mtime_secs INTEGER); CREATE TABLE layouts(id INTEGER,width INTEGER,height INTEGER); INSERT INTO layouts VALUES(103,1024,1024);')
            db.executemany('INSERT INTO source_files VALUES(?,5)', self.source_keys(texture_sources))
            db.commit()
        receipt = texture_cache.with_name(texture_cache.name + '.receipt.json')
        document = dict(self.document, cache_path=CHAR_TEXTURE_CACHE, cache_sha256=sha(texture_cache),
                        rebuilt_cache_sha256=sha(texture_cache), sources=texture_sources)
        receipt.write_text(json.dumps(document))
        graph = ReceiptClosure(self.data, {}, 'wow', 'active')
        record_player_cache(graph, texture_cache)
        self.assertEqual(graph.inputs[CHAR_TEXTURE_CACHE]['identity_status'], 'verified_reproduced_cache')
        self.assertTrue(set(texture_sources).issubset(graph.inputs))
        document['sources'] = self.sources
        receipt.write_text(json.dumps(document))
        graph = ReceiptClosure(self.data, {}, 'wow', 'active')
        record_player_cache(graph, texture_cache)
        self.assertTrue(any(code == 'unverified_cache_build' for code, _, _ in graph.unresolved))

    def test_changed_cache_refused(self):
        with closing(sqlite3.connect(self.cache)) as db:
            db.execute("INSERT INTO choices VALUES (22)")
            db.commit()
        self.assert_refused()

    def test_modified_authenticated_source_refused(self):
        path = self.data / next(iter(self.sources))
        path.write_text("ID,Value\n1,999\n")
        self.assert_refused()

    def test_partial_source_refused(self):
        self.export_receipt["tables"][CUSTOMIZATION_TABLES[0]]["unreadable_records"] = 1
        self.write_export_receipt()
        self.assert_refused()

    def test_omitted_source_receipt_refused(self):
        self.document["sources"].pop(next(iter(self.sources)))
        self.write_receipt()
        self.assert_refused()

    def test_missing_reproduction_receipt_refused(self):
        self.receipt.unlink()
        self.assert_refused()
