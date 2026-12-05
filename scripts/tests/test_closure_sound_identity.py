"""Unlisted sounds identify their format from real extracted bytes, not extension guesses.

Run with GAME_ENGINE_DATA_ROOT set to the extracted game data directory containing
sounds/spells/2998601.ogg and music/53279.mp3, including on leased worktrees.
"""

from pathlib import Path
import hashlib
import json
import os
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).parents[1]))
from asset_closure import RawByteGraph
from closure_receipts import ReceiptClosure
from db2_route_fixture import write_retail_csv_routes
from closure_seeds import Catalogs
from closure_spell_seeds import seed_sound_kits


class SoundIdentityTests(unittest.TestCase):
    def test_native_spell_consumer_uses_only_its_exact_runtime_path(self):
        self.assertIn('GAME_ENGINE_DATA_ROOT', os.environ,
                      'Set GAME_ENGINE_DATA_ROOT to the extracted game data directory')
        source = Path(os.environ['GAME_ENGINE_DATA_ROOT'])
        ogg = (source / 'sounds/spells/2998601.ogg').read_bytes()
        mp3 = (source / 'music/53279.mp3').read_bytes()
        self.assertTrue(ogg.startswith(b'OggS'))
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            (data / 'sounds/spells').mkdir(parents=True)
            (data / 'sounds/spells/2998601.ogg').write_bytes(ogg)
            # An MP3 only at another consumer's path cannot satisfy spell IO.
            (data / 'sounds/53279.mp3').write_bytes(mp3)
            (data / 'sounds/2998603.audio').write_bytes(ogg)
            (data / 'db2/active').mkdir(parents=True)
            table = data / 'db2/active/SoundKitEntry.csv'
            table.write_text('ID,SoundKitID,FileDataID\n424579,135549,2998601\n424580,135549,2998603\n1,135549,53279\n')
            write_retail_csv_routes(data)
            table_receipt = table.parent / 'receipt.json'
            document = json.loads(table_receipt.read_text())
            document['tables']['SoundKitEntry']['content_authenticated'] = True
            table_receipt.write_text(json.dumps(document))
            graph = ReceiptClosure(data, {53279:'sound/music/example.mp3'}, 'wow', 'active')
            (data / 'provenance').mkdir()
            receipt = {'product':'wow','fdid':2998601,'type':'ogg','path':'sounds/spells/2998601.ogg','actual_build':'12.1.5.70448','build_config':'a'*32,'size':len(ogg),'sha256':hashlib.sha256(ogg).hexdigest(),'content_key':hashlib.md5(ogg).hexdigest(),'disposition':'verified_existing'}
            (data / 'provenance/closure-extract.jsonl').write_text(json.dumps(receipt)+'\n')
            seed_sound_kits(graph, Catalogs(graph), {135549})
            result = graph.run()
            rows = {row['fdid']:row for row in result['assets']}
            self.assertTrue(rows[2998601]['present'])
            self.assertEqual(rows[2998601]['identity_status'], 'verified_receipt')
            self.assertEqual(rows[2998601]['locations'], ['sounds/spells/2998601.ogg'])
            self.assertFalse(rows[2998603]['present'])
            self.assertFalse(rows[53279]['present'])
            self.assertTrue(any(row['code']=='unknown_sound_file_type' and row['fdid']==2998603 for row in result['unresolved']))
            self.assertFalse(any(row['code']=='unsupported_spell_sound_format' and row['fdid']==53279 for row in result['unresolved']))

    def test_spell_path_mp3_requires_production_decode_and_matching_receipt(self):
        source = Path(os.environ['GAME_ENGINE_DATA_ROOT'])
        mp3 = (source / 'music/53279.mp3').read_bytes()
        # A plausible header is deliberately not sufficient for receipt admission.
        invalid = b'ID3' + b'\0' * 40
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            (data / 'sounds/spells').mkdir(parents=True)
            (data / 'provenance').mkdir()
            (data / 'db2/active').mkdir(parents=True)
            table = data / 'db2/active/SoundKitEntry.csv'
            table.write_text('ID,SoundKitID,FileDataID\n1,42,53279\n2,42,53280\n')
            write_retail_csv_routes(data)
            table_receipt = table.parent / 'receipt.json'
            document = json.loads(table_receipt.read_text())
            document['tables']['SoundKitEntry']['content_authenticated'] = True
            table_receipt.write_text(json.dumps(document))
            receipts = []
            for fdid, payload in [(53279, mp3), (53280, invalid)]:
                path = f'sounds/spells/{fdid}.ogg'
                (data / path).write_bytes(payload)
                receipts.append({'product':'wow','fdid':fdid,'type':'mp3','path':path,
                                 'actual_build':'12.1.5.70448','build_config':'a'*32,
                                 'size':len(payload),'sha256':hashlib.sha256(payload).hexdigest(),
                                 'content_key':hashlib.md5(payload).hexdigest(),
                                 'disposition':'verified_existing'})
            (data / 'provenance/closure-extract.jsonl').write_text(
                ''.join(json.dumps(receipt) + '\n' for receipt in receipts))
            graph = ReceiptClosure(data, {53279:'sound/real.mp3', 53280:'sound/corrupt.mp3'}, 'wow', 'active')
            seed_sound_kits(graph, Catalogs(graph), {42})
            result = graph.run()
            rows = {row['fdid']:row for row in result['assets']}
            self.assertEqual(rows[53279]['identity_status'], 'verified_receipt')
            self.assertEqual(rows[53279]['locations'], ['sounds/spells/53279.ogg'])
            self.assertNotEqual(rows[53280]['identity_status'], 'verified_receipt')
            rejected = [row['fdid'] for row in result['unresolved'] if row['code'] == 'unsupported_spell_sound_format']
            self.assertEqual(rejected, [53280])

    def test_local_ogg_and_mp3_header_with_visible_unknown_record(self):
        with tempfile.TemporaryDirectory() as tmp:
            d = Path(tmp)
            (d / "db2/fixture").mkdir(parents=True)
            (d / "sounds").mkdir()
            (d / "db2/fixture/SoundKitEntry.csv").write_text(
                "ID,SoundKitID,FileDataID\n1,10,100\n2,10,101\n3,10,102\n"
            )
            (d / "sounds/100.audio").write_bytes(b"OggS" + b"\0" * 28)
            (d / "sounds/101.audio").write_bytes(b"ID3" + b"\0" * 30)
            (d / "sounds/102.audio").write_bytes(b"not audio")
            write_retail_csv_routes(d, d / "db2/fixture")
            g = RawByteGraph(d, {}, "wow", "fixture")
            seed_sound_kits(g, Catalogs(g), {10})
            self.assertEqual(
                sorted(g.assets), [(100, "ogg"), (101, "mp3"), (102, "audio")]
            )
            self.assertEqual(
                [fdid for c, _, fdid in g.unresolved if c == "unknown_sound_file_type"],
                [102],
            )
            self.assertIn("sounds/100.audio", g.assets[(100, "ogg")]["locations"])
            self.assertIn("sounds/spells/100.ogg", g.assets[(100, "ogg")]["locations"])


if __name__ == "__main__":
    unittest.main()
