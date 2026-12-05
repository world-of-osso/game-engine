import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from classify_pinned_census_frontier import classify


class CensusRouteTests(unittest.TestCase):
    def test_table_receipt_route_selects_own_build_not_active_directory_name(self):
        with tempfile.TemporaryDirectory() as directory:
            data = Path(directory)
            active = data / 'db2/active'
            active.mkdir(parents=True)
            for table, build in (('Map', 'a' * 32), ('SpellVisualEffectName', 'b' * 32)):
                (data / f'{table}.json').write_text(json.dumps({
                    'identity': {'product': 'wow', 'build_key': build, 'build': '12.1.5.1'},
                    'tables': {table: {}}}))
            (active / 'receipt-routes.json').write_text(json.dumps({'tables': {
                table + '.csv': {'product': 'wow', 'receipt': f'{table}.json'}
                for table in ('Map', 'SpellVisualEffectName')}}))
            def resolve(product, key, fdid):
                return {'product': product, 'build_key': key, 'resolution_available': True, 'present': key == 'b' * 32}
            row = {'requested_product': 'wow', 'fdid': 42, 'type': 'm2', 'source_edges': [
                {'parent_fdid': None, 'reason': 'SpellVisualEffectName 18 model'}]}
            result = classify(data, row, {}, {}, resolve)
            self.assertEqual(result['pinned_root']['build_key'], 'b' * 32)
            self.assertEqual(result['class'], 'locally_fixable')
            row['source_edges'] = [{'parent_fdid': None, 'reason': 'Map 18 WdtFileDataID'}]
            result = classify(data, row, {}, {}, resolve)
            self.assertEqual(result['pinned_root']['build_key'], 'a' * 32)
            self.assertEqual(result['class'], 'absent_from_build')

    def test_flat_parent_provenance_and_unverified_cache_are_distinct(self):
        row = {'requested_product': 'wow', 'fdid': 42, 'type': 'wmo', 'class': 'absent_from_build',
               'source_edges': [{'parent_fdid': 100, 'parent_product': 'wow', 'parent_build_key': '', 'reason': 'ADT MODF[1]'}]}
        def resolve(product, key, fdid):
            return {'product': product, 'build_key': key, 'resolution_available': True, 'present': True}
        result = classify(Path('/unused'), row, {('wow', 100): 'c' * 32}, {}, resolve)
        self.assertEqual(result['pinned_root']['build_key'], 'c' * 32)
        self.assertEqual(result['class'], 'locally_fixable')
        result = classify(Path('/unused'), row, {}, {}, resolve)
        self.assertEqual(result['route_status'], 'source_route_unverified')
        self.assertNotIn('pinned_root', result)
        row['source_edges'] = [{'parent_fdid': None, 'reason': 'NPC display 12 baked appearance'}]
        result = classify(Path('/unused'), row, {}, {}, resolve)
        self.assertEqual(result['source_routes'][0]['route'], 'unverified_npc_appearance_cache')
        self.assertNotIn('pinned_root', result)


if __name__ == '__main__':
    unittest.main()
