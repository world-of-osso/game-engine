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
from closure_cache_receipts import CUSTOMIZATION_CACHE, CUSTOMIZATION_TABLES, record_customization_cache
from closure_receipts import ReceiptClosure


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
            self.sources[str(path.relative_to(self.data))] = sha(path)
            self.export_receipt["tables"][name] = {
                "csv_sha256": sha(path), "content_authenticated": True, "unreadable_records": 0,
            }
        self.write_export_receipt()
        self.cache = self.data / CUSTOMIZATION_CACHE
        self.cache.parent.mkdir()
        with closing(sqlite3.connect(self.cache)) as db:
            db.executescript("PRAGMA user_version=6; CREATE TABLE source_files(source TEXT,mtime_secs INTEGER); CREATE TABLE choices(id INTEGER); INSERT INTO choices VALUES(11);")
            db.executemany("INSERT INTO source_files VALUES(?, 5)", [(source,) for source in self.sources])
            db.commit()
        self.receipt = self.cache.with_name(self.cache.name + ".receipt.json")
        self.document = {
            "version": 1, "identity": self.identity, "cache_path": CUSTOMIZATION_CACHE,
            "cache_sha256": sha(self.cache), "rebuilt_cache_sha256": sha(self.cache),
            "importer_sha256": "cd" * 32, "sources": self.sources.copy(),
        }
        self.write_receipt()

    def write_receipt(self):
        self.receipt.write_text(json.dumps(self.document))

    def write_export_receipt(self):
        (self.export / "receipt.json").write_text(json.dumps(self.export_receipt))

    def audit(self):
        graph = ReceiptClosure(self.data, {}, "wow", "active")
        record_customization_cache(graph, self.cache)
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
