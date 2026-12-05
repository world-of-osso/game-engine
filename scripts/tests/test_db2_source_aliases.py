"""Declared root aliases require receipts before a parser can see their bytes."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from db2_route_fixture import route_fixture_table, write_retail_csv_routes
from db2_source import RETAIL_ROOT_ALIASES, open_csv, verified_csv_sha256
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
                self.assertEqual(verified_csv_sha256(path), hashlib.sha256(b'ID,Value\n1,original\n').hexdigest())
                path.write_text('ID,Value\n1,modified\n')
                with self.assertRaisesRegex(ValueError, 'SHA-256 differs'):
                    verified_csv_sha256(path)
                with self.subTest(name=name, boundary='hash'):
                    with self.assertRaisesRegex(ValueError, f'{name}: SHA-256 differs'):
                        with open_csv(path):
                            self.fail('unchecked alias')
            # The explicit historical export is not a root alias.
            historical = data / 'db2/12.1.5.70448'
            historical.mkdir()
            table = historical / 'ItemAppearance.csv'
            table.write_text('ID,Value\n2,historical\n')
            with self.assertRaises(FileNotFoundError):
                with open_csv(table):
                    self.fail('strict opener accepted an unrouted historical path')
            write_retail_csv_routes(data, historical, historical.name)
            (data / 'tool').mkdir()
            relative_prefix = data / 'tool/..' / table.relative_to(data)
            with open_csv(relative_prefix) as source:
                self.assertEqual(source.read(), 'ID,Value\n2,historical\n')
            table.write_text('ID,Value\n2,changed\n')
            with self.assertRaisesRegex(ValueError, 'SHA-256 differs'):
                with open_csv(table):
                    self.fail('unchecked historical bytes')

    def test_any_loose_table_name_requires_an_alias_even_if_the_active_table_exists(self):
        with tempfile.TemporaryDirectory() as directory:
            data = Path(directory)
            active = data / 'db2/active'
            active.mkdir(parents=True)
            for name in ('ModelFileData.csv', 'CreatureDisplayInfo.csv', 'ArbitraryTable.csv'):
                (data / name).write_text('ID,Value\n1,original\n')
                (active / name).write_bytes((data / name).read_bytes())
            write_retail_csv_routes(data)
            for name in ('ModelFileData.csv', 'CreatureDisplayInfo.csv', 'ArbitraryTable.csv'):
                with self.subTest(name=name):
                    with self.assertRaisesRegex(ValueError, f'no aliases route for {name}'):
                        with open_csv(data / name):
                            self.fail('loose CSV had no route')

    def test_spawn_anchor_cli_reader_checks_active_bytes(self):
        from test_creature_display_anchor_coverage import read_table

        with tempfile.TemporaryDirectory() as directory:
            data = Path(directory)
            active = data / 'db2/active'
            active.mkdir(parents=True)
            path = active / 'CreatureModelData.csv'
            path.write_text('ID,FileDataID\n1,100\n')
            with self.assertRaises(FileNotFoundError):
                read_table(path)
            write_retail_csv_routes(data)
            self.assertEqual(read_table(path)[1]['FileDataID'], '100')
            path.write_text('ID,FileDataID\n1,200\n')
            with self.assertRaisesRegex(ValueError, 'SHA-256 differs'):
                read_table(path)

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
                saved = index.read_text()
                for path, loader, changed in (
                    (kits, music.load_sound_kit_entries, 'FileDataID,SoundKitID\n301,7\n'),
                    (zone, lambda: music.load_zone_music(by_kit), 'ID,Sounds_0,Sounds_1\n43,7,0\n'),
                ):
                    document = json.loads(saved)
                    del document['tables'][path.name]
                    index.write_text(json.dumps(document))
                    with self.assertRaisesRegex(ValueError, f'no tables route for {path.name}'):
                        loader()
                    index.write_text(saved)
                    path.write_text(changed)
                    with self.assertRaisesRegex(ValueError, f'{path.name}: SHA-256 differs'):
                        loader()


if __name__ == '__main__':
    unittest.main()
