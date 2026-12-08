"""Selected map loading artwork and character-select catalog roots."""

import hashlib
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from asset_closure import RawByteGraph
from closure_receipts import ReceiptClosure
from db2_route_fixture import route_fixture_table
from closure_ui_roots import (
    LOADING_ART, record_character_select_metadata, record_world_class_shields,
    record_world_ui_metadata, seed_loading_art, seed_world_ui_assets,
)


class UiRootsTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.data = Path(temp.name)
        self.put('db2/active/Map.csv', b'ID,LoadingScreenID\n0,4\n1,5\n')
        self.put('db2/active/LoadingScreens.csv', b'ID,MainImageFileDataID,NarrowScreenFileDataID,WideScreenFileDataID,WideScreen169FileDataID\n4,0,301,302,0\n5,305,0,0,0\n664,303,304,0,0\n')
        self.put('db2/active/MapLoadingScreen.csv', b'ID,MapID,LoadingScreenID\n1,0,664\n2,1,5\n')
        for fdid in range(301, 306):
            self.put(f'textures/{fdid}.blp', b'BLP2 fixture')
        for relative in LOADING_ART:
            self.put(relative, b'generated PNG')
        self.entire_source = ['db2/active/ChrRaces.csv', 'db2/active/ChrClasses.csv', 'db2/active/UiTextureKit.csv',
                              'WarbandScene.csv', 'WarbandScenePlacement.csv', 'WarbandScenePlacementOption.csv']
        tables = {}
        for path in self.entire_source:
            content = b'ID,Value\n1,2\n'
            self.put(path, content)
            tables[Path(path).stem] = {'content_authenticated': True, 'unreadable_records': 0,
                                       'csv_sha256': hashlib.sha256(content).hexdigest()}
        for name in ('Map', 'LoadingScreens', 'MapLoadingScreen'):
            content = (self.data / 'db2/active' / f'{name}.csv').read_bytes()
            tables[name] = {'content_authenticated': True, 'unreadable_records': 0,
                            'csv_sha256': hashlib.sha256(content).hexdigest()}
        self.put('db2/active/receipt.json', json.dumps({'identity': {'product': 'wow', 'build': '12.1.5.70448', 'build_key': 'ab'*16}, 'tables': tables}).encode())
        receipt = self.data / 'db2/active/receipt.json'
        for name in tables:
            path = receipt.with_name(f'{name}.csv')
            if path.is_file():
                route_fixture_table(self.data, path, receipt, 'wow')
            else:
                route_fixture_table(self.data, self.data / f'{name}.csv', receipt, 'wow', 'aliases')
        self.put('db2/forever/ChrRaces.csv', b'ID,Value\n95,2\n')

    def put(self, relative, data):
        path = self.data / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)

    def loading_audit(self):
        graph = RawByteGraph(self.data, {}, 'wow', 'active')
        seed_loading_art(graph, [{'id': 0, 'product': 'wow'}])
        return graph.run()

    def test_loading_art_uses_map_and_region_rows_and_main_precedence(self):
        result = self.loading_audit()
        self.assertEqual({row['fdid'] for row in result['assets']}, {301, 302, 303})
        self.assertTrue(all(row['present'] for row in result['assets']))
        inputs = {row['path']: row for row in result['inputs']}
        for name in LOADING_ART:
            self.assertEqual(inputs[name]['identity_status'], 'unverified_generated_artifact')
        self.assertIn('db2/active/MapLoadingScreen.csv', inputs)

    def test_loading_receipt_graph_uses_native_flat_numeric_path(self):
        graph = ReceiptClosure(self.data, {}, 'wow', 'active')
        seed_loading_art(graph, [{'id': 0, 'product': 'wow'}])
        assets = graph.run()['assets']
        self.assertEqual({row['fdid'] for row in assets}, {301, 302, 303})
        self.assertTrue(all(row['present'] and not row['receipt_selected'] for row in assets))
        self.assertEqual({row['locations'][0] for row in assets}, {'textures/301.blp', 'textures/302.blp', 'textures/303.blp'})

    def test_world_ui_sheets_use_exact_flat_paths_and_both_skin_products(self):
        expected = {
            'wow': {131028, 4505182, 1300837, 959719, 137057, 312922,
                    130949, 131129, 1537274, 5390329, 4691255, 133633, 130924,
                    2406979, 2406984, 2406987, 4700695, 4701874, 4701877,
                    6725697, 237699, 237700, 4613342, 4708813, 5228950,
                    136431, 136477, 136484, 4618651, 4618654, 4618663,
                    342529, 342531, 533895, 1083696, 137012, 1113812, 1339312,
                    3509168, 5320671, 5320914, 5423566, 5735970, 7518377, 2829779,
                    131071, 3056750, 3056755, 3058483, 7367529, 1318750, 4614134},
            'wowf': {8311977, 8165538, 8069114, 8069116, 8069118, 8086476, 8187737,
                     7948328, 8069120, 8069122, 8069124, 8063723, 8086434, 8086468,
                     8086474, 8069100, 8069102, 8069104, 8086478},
        }
        for fdids in expected.values():
            for fdid in fdids:
                self.put(f'textures/{fdid}.blp', b'BLP2 sheet fixture')
        missing_path = 'textures/8311977.blp'
        (self.data / missing_path).unlink()
        graph = ReceiptClosure(self.data, {}, 'wow_classic_beta', 'active')
        seed_world_ui_assets(graph)
        rows = [row for row in graph.run()['assets'] if row['type'] == 'blp']
        self.assertEqual({(a['requested_product'], a['fdid']) for a in rows},
                         {(product, fdid) for product, fdids in expected.items() for fdid in fdids})
        for asset in rows:
            path = f"textures/{asset['fdid']}.blp"
            self.assertEqual(asset['locations'], [path])
            self.assertEqual(asset['present'], path != missing_path)
            self.assertFalse(asset['receipt_selected'])

    def test_native_ui_click_requires_its_own_exact_sound_path(self):
        path = 'sounds/ui/567407.ogg'
        self.put('sounds/567407.ogg', b'OggS same sound in the world path')
        for present in (False, True):
            if present:
                self.put(path, b'OggS same sound in the world path')
            graph = ReceiptClosure(self.data, {}, 'wow_classic_beta', 'active')
            seed_world_ui_assets(graph)
            click, = [row for row in graph.run()['assets'] if row['type'] == 'ogg']
            self.assertEqual(click['requested_product'], 'wow')
            self.assertEqual(click['locations'], [path])
            self.assertEqual(click['present'], present)

    def test_selected_class_shields_hash_generated_bytes_and_report_exact_omission(self):
        left = 'ui/endcaps/left/warrior.ktx2'
        right = 'ui/endcaps/right/warrior.ktx2'
        content = b'generated Warrior shield fixture'
        self.put(left, content)
        self.put('ui/endcaps/left/paladin.ktx2', b'out of selection')
        graph = RawByteGraph(self.data, {}, 'wow', 'fixture')
        record_world_class_shields(graph, [{'class': 1}, {'class': 1}, {'class': 99}, {}])
        self.assertEqual(set(graph.inputs), {left})
        self.assertEqual(graph.inputs[left]['sha256'], hashlib.sha256(content).hexdigest())
        self.assertEqual(graph.inputs[left]['identity_status'], 'unverified_generated_artifact')
        self.assertEqual(graph.unresolved, {('missing_generated_ui_art', right, None)})

    def test_world_ui_reads_active_catalogs(self):
        names = {
            'Vignette', 'ChrRaces', 'QuestPOIPoint', 'QuestPOIBlob', 'JournalInstance',
            'Map', 'JournalInstanceEntrance', 'MapDifficulty', 'DungeonEncounter', 'Difficulty',
            'GlobalStrings', 'CooldownSet', 'CooldownSetSpell', 'CooldownSetLinkedSpell',
            'AssistedCombat', 'AssistedCombatStep', 'AssistedCombatRule', 'ModifierTree',
            'SkillLineXTraitTree', 'TradeSkillCategory', 'SpellReagents', 'CraftingQualityAtlasSet',
            'CraftingQuality', 'CraftingReagentQuality', 'MCRSlotXMCRCategory',
            'ModifiedCraftingReagentSlot', 'ModifiedCraftingSpellSlot',
            'UiWidget', 'UiWidgetMap', 'UiWidgetVisualization', 'UiWidgetDataSource',
            'UiWidgetStringSource', 'UiTextureKit', 'WorldStateExpression',
        }
        for index, name in enumerate(sorted(names - {'QuestPOIBlob'}), 1):
            self.put(f'db2/active/{name}.csv', f'ID,Value\n{index},2\n'.encode())
        self.put('db2/fixture/QuestPOIBlob.csv', b'ID,Value\n1,99\n')
        graph = RawByteGraph(self.data, {}, 'wow', 'fixture')
        record_world_ui_metadata(graph)
        result = graph.run()
        self.assertEqual({row['path'] for row in result['inputs']},
                         {f'db2/active/{name}.csv' for name in names - {'QuestPOIBlob'}})
        self.assertIn(('missing_metadata_file', 'db2/active/QuestPOIBlob.csv', None), graph.unresolved)

    def test_missing_loading_texture_and_chrome_remain_exact_requests(self):
        (self.data / 'textures/303.blp').unlink()
        (self.data / LOADING_ART[0]).unlink()
        result = self.loading_audit()
        asset = next(row for row in result['assets'] if row['fdid'] == 303)
        self.assertFalse(asset['present'])
        self.assertEqual(asset['locations'], ['textures/303.blp'])
        self.assertTrue(any(row['code'] == 'missing_generated_ui_art' and row['reason'] == LOADING_ART[0]
                            for row in result['unresolved']))

    def test_character_select_catalogs_use_native_paths_and_distinct_receipts(self):
        graph = ReceiptClosure(self.data, {}, 'wow', 'active')
        record_character_select_metadata(graph)
        for path in self.entire_source:
            self.assertEqual(graph.inputs[path]['identity_status'], 'verified_export')
        forever = 'db2/forever/ChrRaces.csv'
        self.assertEqual(graph.inputs[forever]['identity_status'], 'unverified')
        self.assertTrue(any(code == 'missing_metadata_receipt' and forever in reason
                            for code, reason, _ in graph.unresolved))
