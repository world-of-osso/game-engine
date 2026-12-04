"""The selected player and ADT/WMO surface requests select native Ogg roots."""

import csv
from pathlib import Path
import struct
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from asset_closure import RawByteGraph
from test_asset_closure import chunk


class FootstepRootsTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.data = Path(temp.name)
        tables = {
            'ChrRaceXChrModel': ('ID,ChrRacesID,ChrModelID,Sex', [(1, 1, 1, 0)]),
            'ChrModel': ('ID,DisplayID', [(1, 100)]),
            'CreatureDisplayInfo': ('ID,ModelID,SoundID', [(100, 200, 49)]),
            'CreatureModelData': ('ID,SoundID', [(200, 50)]),
            'CreatureSoundData': ('ID,SoundFootstepID', [(49, 7), (50, 8)]),
            'GroundEffectTexture': ('ID,Sound', [(505, 5)]),
            'TerrainType': ('ID,SoundID', [(0, 1), (2, 3), (4, 5), (5, 6)]),
            'FootstepTerrainLookup': ('CreatureFootstepID,TerrainSoundID,SoundID,SoundIDSplash', [
                (7, 1, 42565, 42787), (7, 3, 42571, 42787), (7, 5, 42572, 42787),
                (7, 6, 42567, 0), (8, 1, 999, 999),
            ]),
            'SoundKit': ('ID', [(42565,), (42567,), (42571,), (42572,), (42787,), (999,)]),
            'SoundKitEntry': ('ID,SoundKitID,FileDataID,Frequency', [
                (1, 42565, 101, 1), (2, 42565, 102, 0), (3, 42567, 103, 2),
                (4, 42571, 104, 1), (5, 42572, 105, 1), (6, 42787, 106, 1),
                (7, 999, 107, 1),
            ]),
        }
        for name, (header, rows) in tables.items():
            path = self.data / 'db2/active' / f'{name}.csv'
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open('w', newline='') as stream:
                writer = csv.writer(stream)
                writer.writerow(header.split(','))
                writer.writerows(rows)
        layer = lambda effect: struct.pack('<IIII', 0, 0, 0, effect)
        self.put('terrain/100.adt', chunk('MHDR', bytes(64), reverse=True) + chunk(
            'MCNK', bytes(128) + chunk('MCLY', layer(505) + layer(99999), reverse=True), reverse=True,
        ))
        # Native prefers nonzero ground type; ties on alpha and texture take last material.
        def material(terrain, texture):
            row = bytearray(64)
            struct.pack_into('<I', row, 12, texture)
            row[31] = 255
            struct.pack_into('<I', row, 32, terrain)
            return row
        self.put('models/200.wmo', chunk('MOHD', bytes(64), reverse=True) + chunk(
            'MOMT', material(2, 10) + material(4, 10) + material(0, 99), reverse=True,
        ))
        for fdid in range(101, 108):
            self.put(f'sounds/{fdid}.ogg', b'OggS sample')

    def put(self, relative, content):
        path = self.data / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)

    def audit(self):
        graph = RawByteGraph(self.data, {}, 'wow', 'active')
        graph.seeds = {'maps': [{'id': 0}], 'characters': [{'race': 1, 'sex': 0}]}
        graph.add(100, 'adt', 'selected tile')
        graph.add(200, 'wmo', 'placed WMO')
        return graph.run()

    def test_actual_surface_and_display_override_select_reachable_nonzero_variants(self):
        result = self.audit()
        audio = {r['fdid']: r for r in result['assets'] if r['type'] == 'ogg'}
        self.assertEqual(set(audio), {101, 103, 105, 106})
        self.assertTrue(all(row['present'] for row in audio.values()))
        self.assertTrue(any('terrain 5 splash' in edge['reason'] for edge in audio[106]['edges']))
        self.assertEqual(audio[105]['locations'], ['sounds/105.ogg'])
        self.assertTrue(any(edge['parent_fdid'] == 200 for edge in audio[105]['edges']))

    def test_missing_nonzero_variant_remains_an_exact_native_file_request(self):
        (self.data / 'sounds/105.ogg').unlink()
        audio = next(r for r in self.audit()['assets'] if r['type'] == 'ogg' and r['fdid'] == 105)
        self.assertFalse(audio['present'])
        self.assertEqual(audio['locations'], ['sounds/105.ogg'])
