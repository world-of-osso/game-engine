"""Declared root aliases require receipts before a parser can see their bytes."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from db2_route_fixture import route_fixture_table, write_retail_csv_routes
from db2_source import RETAIL_ROOT_ALIASES, open_csv
import generate_music_manifest as music


class RoutedAliases(unittest.TestCase):
    def test_every_declared_alias_rejects_missing_index_route_and_changed_bytes(self):
        with tempfile.TemporaryDirectory() as directory:
            data = Path(directory)
            catalog = data / 'db2/active'
            catalog.mkdir(parents=True)
            for name in RETAIL_ROOT_ALIASES:
                path = data / name
                path.write_text('ID,Value\n1,original\n')
                (catalog / name).write_bytes(path.read_bytes())
                with self.subTest(name=name, boundary='index'):
                    with self.assertRaisesRegex(FileNotFoundError, 'receipt-routes.json'):
                        with open_csv(path):
                            self.fail('unchecked alias')
            write_retail_csv_routes(data)
            for name in RETAIL_ROOT_ALIASES:
                path = data / name
                with self.subTest(name=name, boundary='route'):
                    with self.assertRaisesRegex(ValueError, f'no aliases route for {name}'):
                        with open_csv(path):
                            self.fail('unchecked alias')
                route_fixture_table(data, path, catalog / 'receipt.json', 'wow', 'aliases')
                with open_csv(path) as source:
                    self.assertEqual(source.read(), 'ID,Value\n1,original\n')
                path.write_text('ID,Value\n1,modified\n')
                with self.subTest(name=name, boundary='hash'):
                    with self.assertRaisesRegex(ValueError, f'{name}: SHA-256 differs'):
                        with open_csv(path):
                            self.fail('unchecked alias')
            # The explicit historical export is not a root alias.
            historical = data / 'db2/12.1.5.70448'
            historical.mkdir()
            table = historical / 'ItemAppearance.csv'
            table.write_text('ID,Value\n2,historical\n')
            with open_csv(table) as source:
                self.assertEqual(source.read(), 'ID,Value\n2,historical\n')

    def test_music_generator_requires_area_alias_and_active_sound_routes(self):
        with tempfile.TemporaryDirectory() as directory:
            data = Path(directory)
            active = data / 'db2/active'
            active.mkdir(parents=True)
            area = data / 'AreaTable.csv'
            area.write_text('ID,ZoneMusic\n9,42\n')
            (active / area.name).write_bytes(area.read_bytes())
            kits = active / 'SoundKitEntry.csv'
            kits.write_text('FileDataID,SoundKitID\n300,7\n')
            zone = active / 'ZoneMusic.csv'
            zone.write_text('ID,Sounds_0,Sounds_1\n42,7,0\n')
            write_retail_csv_routes(data)
            route_fixture_table(data, area, active / 'receipt.json', 'wow', 'aliases')
            with patch.multiple(music, AREA_TABLE=area, SOUND_KIT_ENTRY=kits, ZONE_MUSIC=zone):
                _, by_kit = music.load_sound_kit_entries()
                self.assertEqual(music.load_zone_music(by_kit)[1]['300'], {'42'})
                self.assertEqual(music.load_areas()['42'][0]['ID'], '9')
                index = active / 'receipt-routes.json'
                document = json.loads(index.read_text())
                del document['aliases']['AreaTable.csv']
                index.write_text(json.dumps(document))
                with self.assertRaisesRegex(ValueError, 'no aliases route for AreaTable.csv'):
                    music.load_areas()
                route_fixture_table(data, area, active / 'receipt.json', 'wow', 'aliases')
                area.write_text('ID,ZoneMusic\n9,43\n')
                with self.assertRaisesRegex(ValueError, 'AreaTable.csv: SHA-256 differs'):
                    music.load_areas()
                kits.write_text('FileDataID,SoundKitID\n301,7\n')
                with self.assertRaisesRegex(ValueError, 'SoundKitEntry.csv: SHA-256 differs'):
                    music.load_sound_kit_entries()
                zone.write_text('ID,Sounds_0,Sounds_1\n43,7,0\n')
                with self.assertRaisesRegex(ValueError, 'ZoneMusic.csv: SHA-256 differs'):
                    music.load_zone_music(by_kit)


if __name__ == '__main__':
    unittest.main()
