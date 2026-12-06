"""Reachable spell roots traverse visual kits, missiles, audio and textures."""
from pathlib import Path
import hashlib
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).parents[1]))
from asset_closure import RawByteGraph
from db2_route_fixture import write_retail_csv_routes
from closure_seeds import Catalogs, seed_icons
from closure_spell_seeds import seed_spell_visuals


class SpellRootsTests(unittest.TestCase):
    def test_real_spell_misc_negative_active_icon_is_not_requested(self):
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            root = data / 'db2/fixture'
            root.mkdir(parents=True)
            (root / 'SpellMisc.csv').write_text(
                'ID,SpellID,DifficultyID,SpellIconFileDataID,ActiveIconFileDataID\n'
                '219040,245234,0,607512,-1\n'
            )
            write_retail_csv_routes(data, root)
            for seed in (seed_icons, seed_spell_visuals):
                with self.subTest(selector=seed.__name__):
                    graph = RawByteGraph(data, {}, 'wow', 'fixture')
                    seed(graph, Catalogs(graph), [245234])
                    manifest = graph.run()
                    self.assertEqual(
                        [(row['fdid'], row['type']) for row in manifest['assets']],
                        [(607512, 'blp')],
                    )
                    self.assertFalse(any(issue['fdid'] == -1 for issue in manifest['unresolved']))

    def test_real_airship_aura_attachment_requests_wmo(self):
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            root = data / 'db2/fixture'
            root.mkdir(parents=True)
            tables = {
                'SpellMisc': 'ID,SpellID\n',
                'SpellXSpellVisual': 'ID,SpellID,SpellVisualID\n440273,468212,151066\n',
                'SpellVisual': 'ID\n151066\n',
                'SpellVisualEvent': 'ID,SpellVisualID,SpellVisualKitID\n394301,151066,214713\n',
                'SpellVisualKit': 'ID\n214713\n',
                'SpellVisualKitModelAttach': 'ID,ParentSpellVisualKitID,SpellVisualEffectNameID\n548787,214713,45813\n',
                'SpellVisualEffectName': 'ID,ModelFileDataID,TextureFileDataID\n45813,4928485,0\n',
            }
            for name, text in tables.items():
                (root / (name + '.csv')).write_text(text)
            write_retail_csv_routes(data, root)
            graph = RawByteGraph(data, {4928485: 'world/wmo/expansion10/arathor/11at_arathor_airship01.wmo'}, 'wow', 'fixture')
            seed_spell_visuals(graph, Catalogs(graph), [468212])
            self.assertEqual(set(graph.assets), {(4928485, 'wmo')})

    def test_spell_visual_chain_and_authored_kit_cycle(self):
        from closure_spell_seeds import seed_spell_visuals
        tables = {
            'SpellMisc': 'ID,SpellID,DifficultyID,SpellIconFileDataID\n1,100,7,72\n',
            'SpellXSpellVisual': 'ID,SpellID,SpellVisualID,SpellIconFileID\n1,100,10,71\n2,999,99,90\n',
            'SpellVisual': 'ID,SpellVisualMissileSetID\n10,20\n99,99\n',
            'SpellVisualEvent': 'ID,SpellVisualID,SpellVisualKitID\n1,10,30\n',
            'SpellVisualKit': 'ID,FallbackSpellVisualKitID\n30,31\n31,30\n',
            'SpellVisualKitEffect': 'ID,ParentSpellVisualKitID,EffectType,Effect\n1,31,5,50\n2,30,99,88\n3,30,2,10\n',
            'SpellVisualKitModelAttach': 'ID,ParentSpellVisualKitID,SpellVisualEffectNameID\n1,30,40\n10,999,42\n',
            'SpellVisualMissile': 'ID,SpellVisualMissileSetID,SpellVisualEffectNameID,SoundEntriesID\n1,20,41,51\n',
            'SpellVisualEffectName': 'ID,ModelFileDataID,TextureFileDataID\n40,60,70\n41,61,0\n42,62,0\n',
            'SoundKitEntry': 'ID,SoundKitID,FileDataID\n1,50,80\n2,51,81\n3,99,90\n4,50,82\n',
        }
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            root = data / 'db2/fixture'
            root.mkdir(parents=True)
            for name, text in tables.items():
                (root / (name + '.csv')).write_text(text)
            write_retail_csv_routes(data, root)
            (data / 'sounds/spells').mkdir(parents=True)
            (data / 'sounds/spells/80.ogg').write_bytes(b'OggSfixture')
            graph = RawByteGraph(data, {60: 'world/a.m2', 61: 'world/b.m2', 62: 'world/c.m2', 80: 'sound/a.ogg', 81: 'sound/b.mp3'}, 'wow', 'fixture')
            seed_spell_visuals(graph, Catalogs(graph), [100])
            self.assertEqual(sorted(graph.assets), [(60, 'm2'), (61, 'm2'), (62, 'm2'), (70, 'blp'), (71, 'blp'), (72, 'blp'), (80, 'ogg'), (81, 'mp3'), (82, 'audio')])
            self.assertTrue(any(code == 'unsupported_spell_kit_effect' and '99' in reason for code, reason, _ in graph.unresolved))
            self.assertTrue(any(code == 'unknown_sound_file_type' and fdid == 82 for code, _, fdid in graph.unresolved))
            result = graph.run()
            self.assertEqual(next(row for row in result['assets'] if row['fdid'] == 80)['present_files'],
                             [{'path': 'sounds/spells/80.ogg', 'size': 11, 'sha256': hashlib.sha256(b'OggSfixture').hexdigest()}])


if __name__ == '__main__':
    unittest.main()
