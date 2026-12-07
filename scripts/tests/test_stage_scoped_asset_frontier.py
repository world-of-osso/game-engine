"""Exact pinned archive range proof and scoped owner publication behavior."""
import hashlib
import struct
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from stage_scoped_asset_frontier import authenticate_range, verify_owner, write_payload
from import_model_asset_chains import create_asset_receipt


def envelope(raw):
    block = b'N' + raw
    header = b'BLTE' + struct.pack('>I', 36) + b'\x0f\0\0\x01'
    header += struct.pack('>II', len(block), len(raw)) + hashlib.md5(block).digest()
    encoding_key = hashlib.md5(header).hexdigest()
    encoded = header + block
    prefix = bytes.fromhex(encoding_key)[::-1] + struct.pack('<I', 30 + len(encoded)) + bytes(10)
    return prefix + encoded, encoding_key


class ScopedFrontierTests(unittest.TestCase):
    def test_archive_range_rejects_wrong_full_key_and_tampered_chunks(self):
        raw = b'BLP2' + bytes(range(32))
        payload, key = envelope(raw)
        content = hashlib.md5(raw).hexdigest()
        self.assertEqual(authenticate_range(payload,key,content,len(raw))[0], raw)
        wrong_key = key[:18] + ('0' if key[18]!='0' else '1') + key[19:]
        for candidate, encoding, ckey, size in (
            (payload,wrong_key,content,len(raw)),
            (payload[:-1]+b'x',key,content,len(raw)),
            (payload,key,'0'*32,len(raw)),
            (payload,key,content,len(raw)+1),
            (payload[:-1],key,content,len(raw)),
        ):
            with self.subTest(encoding=encoding,ckey=ckey,size=size), self.assertRaises(ValueError):
                authenticate_range(candidate,encoding,ckey,size)

    def test_existing_scoped_owner_is_checked_without_staging_duplicate(self):
        raw = b'BLP2' + bytes(range(32))
        identity = dict(product='wow_classic_beta',build='1.60.1.70450',build_key='a'*32)
        receipt = create_asset_receipt(identity,7743333,'blp','textures/7743333.blp',raw,hashlib.md5(raw).hexdigest())
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)/'data';package = Path(tmp)/'package';package.mkdir()
            path = data/receipt['path'];path.parent.mkdir(parents=True);path.write_bytes(raw)
            verify_owner(data,receipt)
            artifacts=[]
            self.assertEqual(write_payload(package,data,receipt,raw,artifacts),'verified_existing')
            self.assertEqual(artifacts,[])
            self.assertFalse((package/receipt['path']).exists())
            path.write_bytes(b'BLP2' + bytes(32))
            with self.assertRaises(ValueError): verify_owner(data,receipt)
            with self.assertRaises(ValueError): write_payload(package,data,receipt,raw,artifacts)


if __name__ == '__main__':
    unittest.main()
