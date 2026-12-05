from contextlib import closing
import hashlib
import json
from pathlib import Path
import sqlite3
import struct
import sys
import tempfile
from types import SimpleNamespace
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from stage_existing_asset_receipts import HIST, PIN, ROOT_TABLES, inspect_asset, qualify_encoding, select_source, stage, validate_format
from stage_pinned_asset_gaps import LEDGER


def fixture_row(path, raw, fdid=1, kind='blp', edge=None):
    return {'fdid': fdid, 'type': kind, 'requested_product': 'wow', 'present': True,
            'identity_status': 'unverified', 'receipt_selected': False, 'asset_build_key': '',
            'locations': [path], 'present_files': [{'path': path, 'size': len(raw), 'sha256': hashlib.sha256(raw).hexdigest()}],
            'source_edges': [edge or {'parent_fdid': 2, 'parent_product': 'wow', 'parent_build_key': '', 'reason': 'WMO MOMT[0]'}]}


def write_root(directory, raw, fdid=1):
    directory.mkdir(parents=True)
    ck = hashlib.md5(raw).digest(); ek = b'e' * 16
    with closing(sqlite3.connect(directory/'resolution.sqlite')) as db:
        with db:
            db.execute('CREATE TABLE resolution(fdid, content_key, encoding_key)')
            db.execute('INSERT INTO resolution VALUES(?, ?, ?)', (fdid, ck, ek))
    entry = bytes([1]) + len(raw).to_bytes(5, 'big') + ck + ek
    page = entry + bytes(1024-len(entry))
    header = struct.pack('>2sBBBHHIIBI', b'EN', 1, 16, 16, 1, 1, 1, 0, 0, 1)
    (directory/'encoding.bin').write_bytes(header + b'\0' + ck + hashlib.md5(page).digest() + page)


class ExistingReceiptTests(unittest.TestCase):
    def test_exact_source_selection_does_not_substitute_authored_build(self):
        roots = {PIN: ('p', 'e'), HIST: ('h', 'e')}
        self.assertEqual(select_source(roots, 'p', set())[0], PIN)
        self.assertEqual(select_source(roots, 'h', set())[0], HIST)
        self.assertEqual(select_source(roots, 'h', {PIN}), (None, 'authored_content_mismatch'))
        self.assertEqual(select_source(roots, 'p', {PIN, HIST}), (None, 'multiple_authored_builds'))
        self.assertEqual(select_source({PIN: ('h', 'e'), HIST: ('h', 'e')}, 'h', set())[0], PIN)

    def test_mp3_native_header_selection(self):
        for raw in (b'ID3 metadata', b'\xff\xfb\x90\x00', b'\0' * 522 + b'\xff\xfb\xa0\x04', b'\0' * 417 + b'\xff\xfb\x90\x04'):
            validate_format(raw, 'mp3', hashlib.md5(raw).hexdigest())
        for raw in (b'OggS', b'', b'\0' * 1024, b'\xff\xfb\xff\x00'):
            with self.assertRaisesRegex(ValueError, 'native MP3'):
                validate_format(raw, 'mp3', '')

    def test_encoding_requires_size_and_selected_key(self):
        receipt = {'build_config': PIN, 'content_key': 'a'*32, 'encoding_key': 'b'*32, 'size': 10}
        for entry in ((9, [bytes.fromhex('b'*32)]), (10, [bytes.fromhex('c'*32)])):
            row = {'status': 'candidate', 'receipt': receipt.copy()}
            qualify_encoding(row, {PIN: {bytes.fromhex('a'*32): entry}})
            self.assertEqual(row['status'], 'encoding_mismatch')
            self.assertNotIn('receipt', row)

    def test_package_appends_only_ledger_and_never_copies_payload(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder); data = root/'data'; cache = root/'cache'; package = root/'package'
            raw = b'BLP2 fixture'; path = 'textures/1.blp'
            (data/'textures').mkdir(parents=True); (data/path).write_bytes(raw)
            (data/'provenance').mkdir(); old = b'{"path":"unrelated"}\n'
            (data/LEDGER).write_bytes(old)
            (data/'db2/active').mkdir(parents=True); (data/'db2/source').mkdir()
            receipt = {'identity': {'product': 'wow', 'build_key': PIN, 'build': '12.1.5.70448'}, 'tables': {}}
            routes = {}
            for _, table in ROOT_TABLES:
                csv = b'ID\n1\n'; (data/'db2/active'/f'{table}.csv').write_bytes(csv)
                receipt['tables'][table] = {'csv_sha256': hashlib.sha256(csv).hexdigest(), 'content_authenticated': True}
                routes[f'{table}.csv'] = {'product': 'wow', 'receipt': 'db2/source/receipt.json'}
            (data/'db2/source/receipt.json').write_text(json.dumps(receipt))
            (data/'db2/active/receipt-routes.json').write_text(json.dumps({'tables': routes}))
            write_root(cache/'wow'/PIN/'schema-2', raw)
            write_root(cache/'wow'/HIST/'schema-2', b'BLP2 another build')
            inventory = root/'inventory.jsonl'; inventory.write_text(json.dumps(fixture_row(path, raw))+'\n')
            digest = hashlib.sha256(old).hexdigest()
            stage(SimpleNamespace(data=data, cache=cache, package=package, inventory=inventory, ledger_sha256=digest, census_sha256='0'*64))
            manifest = json.loads((package/'manifest.json').read_text())
            self.assertEqual([a['path'] for a in manifest['artifacts']], [LEDGER])
            self.assertEqual(manifest['artifacts'][0]['expected_before_sha256'], digest)
            staged = (package/LEDGER).read_bytes()
            self.assertTrue(staged.startswith(old)); self.assertEqual((data/LEDGER).read_bytes(), old)
            row = json.loads(staged[len(old):]); self.assertEqual(row['content_key'], hashlib.md5(raw).hexdigest())
            self.assertEqual(row['disposition'], 'verified_existing'); self.assertEqual(row['build_config'], PIN)
            self.assertEqual((data/path).read_bytes(), raw); self.assertFalse((package/path).exists())
            with self.assertRaisesRegex(ValueError, 'differs from frozen census'):
                inspect_asset(fixture_row(path, b'BLP2 changed'), [], data, {}, {})


if __name__ == '__main__':
    unittest.main()
