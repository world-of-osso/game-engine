import hashlib
from pathlib import Path
import sys
import tempfile
import sqlite3
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from stage_pinned_asset_gaps import BUILD, PIN, absence, classify_rejection, stage_payload, check_format


class PinnedGapPayloadTests(unittest.TestCase):
    def test_scoped_and_flat_receipts_authenticate_selected_bytes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            package, data = root / 'package', root / 'data'
            package.mkdir()
            data.mkdir()
            payload = b'BLP2 authentic fixture'
            ck = hashlib.md5(payload).hexdigest()
            source = root / 'raw.dat'
            source.write_bytes(payload)
            identity = {'product': 'wow', 'build': BUILD, 'build_key': PIN}
            for fdid, path in [(123, 'products/wow/<receipt-build-key>/textures/123.blp'),
                               (456, 'textures/456.blp')]:
                row = {'fdid': fdid, 'type': 'blp', 'expected_paths': [path]}
                scoped, receipt = stage_payload(row, source, package, data, identity, len(payload), ck, '0' * 32)
                self.assertEqual(scoped, fdid == 123)
                self.assertEqual(receipt['content_key'], ck)
                self.assertEqual(receipt['sha256'], hashlib.sha256(payload).hexdigest())
                self.assertEqual((package / receipt['path']).read_bytes(), payload)
                self.assertFalse((data / receipt['path']).exists())

    def test_rejects_wrong_content_and_existing_destination(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            package, data = root / 'package', root / 'data'
            package.mkdir()
            (data / 'textures').mkdir(parents=True)
            canonical = data / 'textures/1.blp'
            canonical.write_bytes(b'BLP2 other source')
            source = root / 'raw.dat'
            payload = b'BLP2 exact source'
            source.write_bytes(payload)
            row = {'fdid': 1, 'type': 'blp', 'expected_paths': ['textures/1.blp']}
            with self.assertRaisesRegex(ValueError, 'length/MD5 mismatch'):
                stage_payload(row, source, package, data, {}, len(payload), 'f' * 32, '0' * 32)
            with self.assertRaisesRegex(ValueError, 'conflicting canonical payload'):
                stage_payload(row, source, package, data, {}, len(payload), hashlib.md5(payload).hexdigest(), '0' * 32)
            self.assertEqual(canonical.read_bytes(), b'BLP2 other source')
            self.assertFalse((package / 'textures/1.blp').exists())

    def test_adt_checks_version_and_chunk_end(self):
        adt = b'REVM\x04\x00\x00\x00\x12\x00\x00\x00' + b'RDHM\x04\x00\x00\x00abcd'
        check_format(adt, 'adt', hashlib.md5(adt).hexdigest())
        with self.assertRaisesRegex(ValueError, 'bounds'):
            check_format(adt[:-1], 'adt', '')
        with self.assertRaisesRegex(ValueError, 'MVER version 18'):
            check_format(adt[:8] + b'\x11\0\0\0' + adt[12:], 'adt', '')

    def test_absence_is_specific_to_the_requested_pinned_root(self):
        with sqlite3.connect(':memory:') as db:
            db.execute('CREATE TABLE resolution(fdid, content_key, encoding_key)')
            root = Path('/nonexistent')
            gap = {'requested_product': 'wow', 'class': 'absent_from_build', 'fdid': 123,
                   'pinned_root': {'product': 'wow', 'build_key': PIN}}
            self.assertEqual(absence(gap, db, root, root, [])['status'], 'absent_from_pinned_root')
            with self.assertRaisesRegex(ValueError, 'pinned root absence'):
                absence(dict(gap, pinned_root={'product': 'wow', 'build_key': '0' * 32}), db, root, root, [])
            db.execute('INSERT INTO resolution VALUES(123, ?, ?)', (b'c' * 16, b'e' * 16))
            with self.assertRaisesRegex(ValueError, 'pinned root absence'):
                absence(gap, db, root, root, [])

    def test_wmo_and_m3dt_bytes_are_not_m2(self):
        for payload in (b'REVM\x04\0\0\0\x11\0\0\0DHOM', b'M3DT unsupported'):
            with self.assertRaisesRegex(ValueError, 'expected m2 magic'):
                check_format(payload, 'm2', hashlib.md5(payload).hexdigest())

    def test_rejection_format_requires_authenticated_bytes(self):
        wmo, m3dt = b'REVM\x04\0\0\0\x11\0\0\0DHOM', b'M3DT unsupported'
        self.assertEqual(classify_rejection('m2', wmo, hashlib.md5(wmo).hexdigest(), hashlib.md5(wmo).hexdigest()),
                         'm2_request_wmo_bytes')
        self.assertEqual(classify_rejection('m2', m3dt, hashlib.md5(m3dt).hexdigest(), hashlib.md5(m3dt).hexdigest()),
                         'unsupported_m3dt')
        for header in (wmo, m3dt):
            self.assertEqual(classify_rejection('m2', header, hashlib.md5(header).hexdigest(), 'f' * 32),
                             'payload_validation_failed')
        self.assertEqual(classify_rejection('blp', wmo, hashlib.md5(wmo).hexdigest(), hashlib.md5(wmo).hexdigest()),
                         'payload_validation_failed')


if __name__ == '__main__':
    unittest.main()
