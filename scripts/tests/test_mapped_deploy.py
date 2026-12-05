import json
import sqlite3
import subprocess
import tempfile
import unittest
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import mapped_deploy
import player_bundle


class MappedDeployTest(unittest.TestCase):
    def test_pack_upload_and_check_only_include_packs_absent_from_live_index(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            output = root / 'output'
            output.mkdir()
            pack_cache = root / 'pack-cache'
            (pack_cache / 'packs').mkdir(parents=True)
            (pack_cache / 'indexes').mkdir(parents=True)
            old_pack = 'a' * 64
            new_pack = 'b' * 64
            index_hash = 'c' * 64
            # Real shapes: the file manifest has no chunk refs; the pack index carries them.
            manifest = {'files': [{'path': 'asset', 'size': 1, 'sha256': 'd' * 64}]}
            pack_index = {'version': 2, 'format_version': 1,
                          'files': [{'path': 'asset', 'size': 1, 'sha256': 'd' * 64,
                                     'chunks': [{'pack': old_pack}, {'pack': new_pack}]}]}
            (output / 'manifest.json').write_text('{}')
            (pack_cache / 'manifest-v2.json').write_text('{}')
            (pack_cache / 'manifest-v3.json').write_text(json.dumps({'index': {'sha256': index_hash}}))
            import gzip
            (pack_cache / 'indexes' / f'{index_hash}.json.gz').write_bytes(
                gzip.compress(json.dumps(pack_index).encode()))
            calls = root / 'calls.jsonl'
            rclone = root / 'rclone'
            rclone.write_text(f'''#!/usr/bin/env python3
import json, sys
with open({str(calls)!r}, 'a') as output:
    output.write(json.dumps(sys.argv[1:]) + "\\n")
''')
            rclone.chmod(0o755)

            mapped_deploy.publish({}, manifest, mapped_deploy.identities(manifest), output,
                                  pack_cache, 'woo-r2:worldofosso-client', str(rclone),
                                  live_packs={old_pack})

            pack_upload = output / 'pack-upload.txt'
            self.assertEqual(pack_upload.read_text(), f'{new_pack}\n')
            commands = [json.loads(line) for line in calls.read_text().splitlines()]
            for name in ('copy', 'check'):
                command = next(args for args in commands if args[0] == name)
                files_from = command[command.index('--files-from') + 1]
                self.assertEqual(files_from, str(pack_upload))
                self.assertEqual(Path(files_from).read_text(), f'{new_pack}\n')

    def test_live_pack_index_checks_root_hash_and_sizes(self):
        import gzip
        import hashlib

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            body = json.dumps({'version': 2, 'format_version': 1, 'files': []}).encode()
            compressed = gzip.compress(body, mtime=0)
            root_manifest = {'version': 3, 'index': {
                'sha256': hashlib.sha256(compressed).hexdigest(),
                'size': len(compressed), 'uncompressed_size': len(body),
            }}
            root_path = root / 'manifest-v3.json'
            index_path = root / 'index.json.gz'
            root_path.write_text(json.dumps(root_manifest))
            index_path.write_bytes(compressed)
            self.assertEqual(mapped_deploy.read_live_pack_manifest(root_path, index_path),
                             {'version': 2, 'format_version': 1, 'files': []})
            root_manifest['index']['size'] += 1
            root_path.write_text(json.dumps(root_manifest))
            with self.assertRaisesRegex(ValueError, 'size differs'):
                mapped_deploy.read_live_pack_manifest(root_path, index_path)

    def test_upload_rejects_mutated_source_before_publishing_manifests(self):
        import hashlib
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / 'source'
            source.write_bytes(b'mutated!')
            manifest = {'files': [{'path': 'data/cache/catalog.sqlite', 'size': 8,
                                   'sha256': hashlib.sha256(b'expected').hexdigest()}]}
            rclone = root / 'rclone'
            rclone.write_text('''#!/usr/bin/env python3
import pathlib, sys
args = sys.argv[1:]
if args[0] == "rcat":
    path = pathlib.Path(args[1]); path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(sys.stdin.buffer.read())
elif args[0] == "deletefile":
    pathlib.Path(args[1]).unlink(missing_ok=True)
else:
    raise SystemExit("unexpected publication: " + args[0])
''')
            rclone.chmod(0o755)
            with self.assertRaisesRegex(ValueError, 'data/cache/catalog.sqlite'):
                mapped_deploy.publish({'data/cache/catalog.sqlite': source}, manifest,
                                      {}, root / 'output', root / 'packs',
                                      str(root / 'remote'), str(rclone))
            self.assertFalse((root / 'remote/manifest.json').exists())
            self.assertFalse((root / 'remote/manifest-v2.json').exists())

    def test_dry_run_generates_both_manifests_and_removes_deleted_files(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / 'root'
            root.mkdir()
            subprocess.run(['git', 'init', '-q', str(root)], check=True)
            (root / 'godot').mkdir()
            (root / 'godot/project.godot').write_text('project')
            subprocess.run(['git', '-C', str(root), 'add', 'godot'], check=True)
            for name in player_bundle.DATA_DIRS:
                (root / 'data' / name).mkdir(parents=True)
            (root / 'data/cache/model-asset-index.json').write_text('{"version":1,"assets":[]}')
            with sqlite3.connect(root / 'data/cache/housing.sqlite') as catalog:
                catalog.execute('CREATE TABLE housing_catalog_build (build_key TEXT)')
                catalog.execute('INSERT INTO housing_catalog_build VALUES ("fixture")')
                catalog.execute('CREATE TABLE housing_catalog_record '
                                '(build_key TEXT, table_name TEXT, record_id INTEGER, fields_json TEXT)')
            db2_tables = {
                'UiMap.csv': 'ID,System,Type,ParentUiMapID',
                'UiMapXMapArt.csv': 'UiMapID,UiMapArtID,PhaseID',
                'UiMapArt.csv': 'ID,UiMapArtStyleID,HighlightFileDataID',
                'UiMapArtStyleLayer.csv': 'UiMapArtStyleID,LayerIndex,LayerWidth,LayerHeight,TileWidth,TileHeight',
                'UiMapArtTile.csv': 'LayerIndex,UiMapArtID,FileDataID,ColIndex,RowIndex',
                'UiMapAssignment.csv': 'UiMapID,WMOGroupID,MapID',
                'UiTextureAtlasMember.csv': 'UiTextureAtlasID',
                'UiTextureAtlas.csv': 'ID,FileDataID,UiTextureAtlasSetID',
            }
            from db2_route_fixture import write_retail_csv_routes
            for version, build, product in (('active', '12.1.5.70961', 'wow'),
                                             ('1.60.1.70938', '1.60.1.70938', 'wowf')):
                table_dir = root / 'data/db2' / version
                table_dir.mkdir(parents=True)
                for name, columns in db2_tables.items():
                    (table_dir / name).write_text(columns + '\n')
                write_retail_csv_routes(root / 'data', table_dir, build, product)
            asset = root / 'data/textures/example.blp'
            asset.write_bytes(b'asset')
            windows = root / 'windows'
            windows.mkdir()
            for name in ('godot.exe', 'game_engine_godot.dll', 'game-engine-windows-x86_64.exe'):
                (windows / name).write_text(name)
            generated = root / 'generated'
            player_bundle.write_extension_config(generated, 'linux-x86_64')
            output = root / 'out'
            packs = root / 'packs'
            mapped_deploy.build(root, generated, windows, output, packs)
            first = json.loads((output / 'manifest.json').read_text())
            first_v2 = json.loads((packs / 'manifest-v2.json').read_text())
            import gzip
            import hashlib
            root_bytes = (packs / 'manifest-v3.json').read_bytes()
            self.assertLess(len(root_bytes), 512)
            revision = json.loads(root_bytes)
            self.assertEqual(revision['version'], 3)
            index = revision['index']
            compressed = (packs / 'indexes' / (index['sha256'] + '.json.gz')).read_bytes()
            self.assertEqual(hashlib.sha256(compressed).hexdigest(), index['sha256'])
            self.assertEqual(len(compressed), index['size'])
            body = gzip.decompress(compressed)
            self.assertEqual(len(body), index['uncompressed_size'])
            self.assertEqual(json.loads(body), first_v2)
            mapped_deploy.build(root, generated, windows, output, packs)
            self.assertEqual((packs / 'manifest-v3.json').read_bytes(), root_bytes)
            self.assertEqual([entry['path'] for entry in first['files']],
                             [entry['path'] for entry in first_v2['files']])
            asset.unlink()
            mapped_deploy.build(root, generated, windows, output, packs)
            second = json.loads((output / 'manifest.json').read_text())
            self.assertNotIn('data/textures/example.blp', [entry['path'] for entry in second['files']])
            self.assertEqual((output / 'delete.txt').read_text(), 'data/textures/example.blp\n')


if __name__ == '__main__':
    unittest.main()
