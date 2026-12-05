#!/usr/bin/env python3
"""Route a missing-asset frontier by explicit parent or DB2 table receipts.

A cached NPC appearance with unverified build is not a DB2 table receipt.
Record it as such; neither active Retail nor an unrelated product is a route.
"""
import argparse
from collections import Counter
from functools import lru_cache
import json
from pathlib import Path
import re
import subprocess

from stage_pinned_asset_gaps import connect, lookup, PIN, BETA

ROOT_TABLES = (
    (re.compile(r'^Map \d+ WdtFileDataID$'), 'Map'),
    (re.compile(r'^game object template \d+ display \d+$'), 'GameObjectDisplayInfo'),
    (re.compile(r'^SpellVisualEffectName \d+ model$'), 'SpellVisualEffectName'),
)


def identity(row):
    return row['requested_product'], row['fdid'], row['type']


def routed_table(data, product, table):
    directory = 'db2/active' if product == 'wow' else 'db2/forever'
    routes = json.loads((data / directory / 'receipt-routes.json').read_text())
    route = routes['tables'][table + '.csv']
    receipt = json.loads((data / route['receipt']).read_text())
    source = receipt['identity']
    if (route['product'], source['product']) != (product, product):
        raise ValueError(f'{table}: routed product differs from {product}')
    if table not in receipt['tables']:
        raise ValueError(f'{table}: missing table receipt')
    return {'product': product, 'build_key': source['build_key'], 'build': source['build'],
            'table': table, 'receipt': route['receipt']}


def parents_from_classifications(paths):
    parents = {}
    prior = {}
    for path in paths:
        for line in path.open():
            row = json.loads(line)
            prior[identity(row)] = row
            if row['status'] != 'staged':
                continue
            receipt = row['receipt']
            if 'build_config' in receipt:
                parents[receipt['product'], receipt['fdid']] = receipt['build_config']
    return parents, prior


def verified_flat_parents(manifest, wanted):
    """Read only wanted parent rows, without materializing the full graph."""
    found = {}
    active = False
    item = []
    with subprocess.Popen(['zstd', '-dc', str(manifest)], stdout=subprocess.PIPE, text=True) as process:
        for line in process.stdout:
            if not active:
                if line.startswith('  "assets": ['):
                    active = True
                continue
            if line.startswith('  ]'):
                active = False
                break
            if line.startswith('    {') and not item:
                item = [line]
                continue
            if not item:
                continue
            item.append(line)
            if not line.startswith('    }'):
                continue
            row = json.loads(''.join(item).rstrip().removesuffix(','))
            item = []
            identity = (row['requested_product'], row['fdid'])
            if identity not in wanted or row['receipt_selected'] or row['identity_status'] != 'verified_receipt':
                continue
            keys = row.get('file_receipt_build_keys', [])
            if len(keys) == 1:
                found.setdefault(identity, set()).add(keys[0])
        for _ in process.stdout:
            pass
        if process.wait() != 0 or item:
            raise ValueError('incomplete compressed manifest')
    return {identity: next(iter(keys)) for identity, keys in found.items() if len(keys) == 1}


def route_edge(data, row, edge, flat_parents, prior):
    product = row['requested_product']
    if product == 'wow_classic_beta' and row['metadata_build'] == '1.60.1.70205':
        return {'product': product, 'build_key': BETA, 'route': 'recorded_inactive_source_build'}
    if edge['parent_fdid']:
        parent_product = edge['parent_product']
        if parent_product != product:
            raise ValueError(f'parent-product mismatch {identity(row)}: {edge}')
        build = edge['parent_build_key'] or flat_parents.get((parent_product, edge['parent_fdid']))
        return {'product': product, 'build_key': build, 'parent_fdid': edge['parent_fdid'],
                'route': 'binary_parent' if build else 'unverified_binary_parent'}
    reason = edge['reason']
    for pattern, table in ROOT_TABLES:
        if pattern.fullmatch(reason):
            return {'route': 'db2_table', **routed_table(data, product, table)}
    if re.fullmatch(r'NPC display \d+ baked appearance', reason):
        return {'product': product, 'build_key': None, 'route': 'unverified_npc_appearance_cache'}
    return {'product': product, 'build_key': None, 'route': 'unmapped_source_edge', 'reason': reason}


def classify(data, row, flat_parents, prior, resolve):
    routes = [route_edge(data, row, e, flat_parents, prior) for e in row['source_edges']]
    keys = {(r['product'], r['build_key']) for r in routes if r['build_key']}
    product = row['requested_product']
    if row.get('asset_build_key'):
        keys.add((product, row['asset_build_key']))
    exact_roots = [resolve(p, key, row['fdid']) for p, key in sorted(keys)]
    evidence = dict(row, source_routes=routes, routed_roots=exact_roots)
    if not keys or any(not r['build_key'] for r in routes):
        # Previous residuals retain their independent exact-root evidence, but
        # a previous candidate is not proof of the source of an unverified cache.
        if identity(row) in prior:
            previous = prior[identity(row)]
            evidence['prior_classification'] = previous['status']
            evidence['prior_root_evidence'] = previous.get('pinned_root')
        if not keys:
            if 'pinned_root' in evidence:
                evidence['audit_pin_candidate_only'] = evidence.pop('pinned_root')
            evidence['route_status'] = 'source_route_unverified'
            return evidence
        evidence['route_status'] = 'partial_source_route'
        return evidence
    if len(keys) != 1:
        evidence['route_status'] = 'multiple_exact_source_builds'
        return evidence
    selected = exact_roots[0]
    evidence['pinned_root'] = selected
    evidence['class'] = ('locally_fixable' if selected['present'] else 'absent_from_build') if selected['resolution_available'] else 'source_build_unresolved'
    evidence['route_status'] = 'exact_source_build'
    return evidence


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('data', 'cache', 'inventory', 'output', 'new-output'):
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--prior', type=Path, action='append', required=True)
    parser.add_argument('--manifest', type=Path, required=True)
    args = parser.parse_args()
    flat, previous = parents_from_classifications(args.prior)
    wanted = set()
    for line in args.inventory.open():
        row = json.loads(line)
        for edge in row['source_edges']:
            parent = edge['parent_product'], edge['parent_fdid']
            if edge['parent_fdid'] and not edge['parent_build_key'] and parent not in flat:
                wanted.add(parent)
    flat.update(verified_flat_parents(args.manifest, wanted))

    @lru_cache(maxsize=None)
    def database(product, key):
        path = args.cache / product / key / 'schema-2/resolution.sqlite'
        return connect(path) if path.is_file() else None

    def resolve(product, key, fdid):
        db = database(product, key)
        row = lookup(db, fdid) if db is not None else None
        return {'product': product, 'build_key': key, 'resolution_available': db is not None,
                'present': row is not None, 'content_key': row[0] if row else None,
                'encoding_key': row[1] if row else None}

    counts = Counter()
    with args.output.open('w') as out, args.new_output.open('w') as new:
        for line in args.inventory.open():
            row = classify(args.data, json.loads(line), flat, previous, resolve)
            counts[(row['route_status'], row['class'])] += 1
            encoded = json.dumps(row, separators=(',', ':')) + '\n'
            out.write(encoded)
            if identity(row) not in previous:
                if row['route_status'] != 'exact_source_build':
                    counts[('new', row['route_status'])] += 1
                elif row['pinned_root']['build_key'] == PIN:
                    new.write(encoded)
                else:
                    counts[('new', 'non_pinned_build')] += 1
    print(json.dumps({':'.join(k): v for k, v in sorted(counts.items())}, indent=2))


if __name__ == '__main__':
    main()
