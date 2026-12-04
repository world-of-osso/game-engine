"""Selected ADT regions select native zone music and ambience files."""

import csv
from pathlib import Path
import struct
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from asset_closure import RawByteGraph
from test_asset_closure import chunk


class ZoneMusicTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.data = Path(temp.name)
        self.put_csv('AreaTable.csv', ['ID', 'ParentAreaID'], [(9, 6170), (6170, 12), (12, 0), (46, 0)])
        self.put_csv('music_zone_links.csv', ['fdid', 'ext', 'extracted', 'area_id'], [
            (300, 'mp3', 1, 12), (301, 'ogg', 1, 12), (302, 'mp3', 1, 46),
            (303, 'mp3', 1, 9), (304, 'mp3', 0, 12), (305, 'mp3', 1, 12),
        ])
        self.put_csv('music_manifest.csv', ['fdid', 'ext', 'extracted', 'wow_path', 'area_ids'], [
            (305, 'mp3', 1, 'sound/ambient/forest.mp3', '12|46'),
        ])
        root_header = lambda area: bytes(0x34) + struct.pack('<I', area) + bytes(128-0x38)
        self.put('terrain/100.adt', chunk('MHDR', bytes(64), reverse=True)
                 + chunk('MCNK', root_header(9), reverse=True)
                 + chunk('MCNK', root_header(46), reverse=True))
        self.put('sound/music/300.ogg', b'OggS preferred')
        self.put('music/300.mp3', b'ID3 shadowed')
        self.put('music/301.ogg', b'OggS local')
        self.put('music/302.mp3', b'ID3 other zone')
        self.put('music/305.mp3', b'ID3 ambient')

    def put(self, relative, data):
        path = self.data / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)

    def put_csv(self, relative, header, rows):
        with (self.data / relative).open('w', newline='') as stream:
            writer = csv.writer(stream)
            writer.writerow(header)
            writer.writerows(rows)

    def audit(self):
        graph = RawByteGraph(self.data, {}, 'wow', 'active')
        graph.seeds = {'maps': [{'id': 0, 'tiles': [[31, 47]]}]}
        graph.add(100, 'adt', 'selected tile')
        return graph.run()

    def test_music_roots_follow_native_zone_and_preferred_path(self):
        result = self.audit()
        audio = {r['fdid']: r for r in result['assets'] if r['type'] in ('mp3', 'ogg')}
        self.assertEqual(set(audio), {300, 301, 302, 305})
        self.assertEqual(audio[300]['locations'], ['sound/music/300.ogg'])
        self.assertEqual(audio[301]['locations'], ['music/301.ogg'])
        self.assertEqual(audio[302]['locations'], ['music/302.mp3'])
        self.assertEqual({edge['reason'] for edge in audio[305]['edges']}, {'ADT root zone 12 ambient', 'ADT root zone 46 ambient'})
        self.assertTrue(all(row['present'] for row in audio.values()))

    def test_absent_authored_track_is_a_missing_file_not_silent_music_omission(self):
        (self.data / 'music/301.ogg').unlink()
        result = self.audit()
        audio = next(r for r in result['assets'] if r['fdid'] == 301)
        self.assertFalse(audio['present'])
        self.assertEqual(audio['locations'], ['music/301.ogg'])
