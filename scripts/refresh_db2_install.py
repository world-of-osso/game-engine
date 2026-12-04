#!/usr/bin/env python3
"""Re-export consumed Retail DB2s from the authenticated active local install.

No canonical writes. Definitions must be a clean WoWDBDefs checkout at DBD_COMMIT.
The server supplies its existing sparse WDC5 decoder; world.db stays untouched.
"""
import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import struct
import sys
import sqlite3

import db2_dbd
import export_db2_csv as wdc
from closure_db2_policy import parse_external_key_ids, parse_keyring_ids
from closure_nonmodel_receipts import RETAIL_ROOT_ALIASES
from server_db2 import SERVER_SCRIPTS, db2_casc
from stage_mount_model_assets import authenticate_install

DBD_COMMIT = 'd6f50d4f351193e84226aa62a36faa0f58528afa'


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def consumed_tables(engine, server, definitions):
    names = {p.stem for p in definitions.glob('*.dbd')}
    consumed = set()
    for root in (engine / 'data', server / 'data/db2'):
        for path in root.glob('*.csv'):
            if path.stem in names:
                consumed.add(path.stem)
        if root.name == 'db2':
            for path in root.glob('*/*.csv'):
                if path.stem in names:
                    consumed.add(path.stem)
    # Both existing snapshots and code consumers, including SQL/JSON-only catalogs.
    for root in (engine / 'scripts', engine / 'godot', engine / 'tools', server / 'scripts', server / 'src', server / 'crates'):
        for path in root.rglob('*'):
            if path.suffix not in ('.py', '.rs', '.sql') or 'fixtures' in path.parts or 'target' in path.parts:
                continue
            tokens = set(re.findall(r'''["']([A-Z][A-Za-z0-9]+)(?:\.csv)?["']''', path.read_text()))
            consumed.update(names & tokens)
    catalog = engine / 'data/cache/housing.sqlite'
    if catalog.exists():
        with sqlite3.connect(f'file:{catalog}?mode=ro', uri=True) as connection:
            consumed.update(row[0] for row in connection.execute(
                'SELECT DISTINCT table_name FROM housing_catalog_source'))
    return sorted(consumed)


def table_fdids(listfile, tables):
    wanted = {t.lower(): t for t in tables}
    result = {}
    with listfile.open() as stream:
        for line in stream:
            fdid, name = line.rstrip().split(';', 1)
            if name.lower().startswith('dbfilesclient/') and name.lower().endswith('.db2'):
                table = wanted.get(Path(name).stem.lower())
                if table:
                    result[table] = int(fdid)
    missing = set(tables) - result.keys()
    if missing:
        raise ValueError(f'listfile missing DB2 IDs: {sorted(missing)}')
    return result


def validate_definitions(checkout, commit):
    revision = subprocess.check_output(['git', '-C', str(checkout), 'rev-parse', 'HEAD'], text=True).strip()
    dirty = subprocess.check_output(['git', '-C', str(checkout), 'status', '--porcelain', '--untracked-files=no'], text=True)
    if revision != commit or dirty:
        raise ValueError(f'WoWDBDefs must be clean at {commit}; got {revision}')
    return checkout / 'definitions'


def active_key_sources(install, data, identity):
    from closure_casc import installed_products

    rows = [row for row in installed_products(install) if row['Product'] == identity['product']]
    if len(rows) != 1 or rows[0]['Build Key'] != identity['build_key']:
        raise ValueError('key census does not match the active source build')
    ring = rows[0]['KeyRing']
    ring_path = install / 'Data/config' / ring[:2] / ring[2:4] / ring
    if hashlib.md5(ring_path.read_bytes()).hexdigest() != ring:
        raise ValueError('active KeyRing content key mismatch')
    return {'build_info': install / '.build.info', 'keyring': ring_path,
            'external': data / 'tactkeys/WoW.txt'}


def snapshot_key_census(output, identity, payloads):
    directory = output / 'key-census'
    directory.mkdir(parents=True, exist_ok=True)
    census = {name: identity[name] for name in ('product', 'build', 'build_key')}
    for name, raw in payloads.items():
        path = directory / name
        path.write_bytes(raw)
        census[name] = {'path': str(path.relative_to(output)), 'sha256': sha(path)}
    keys = parse_external_key_ids(payloads['external']) | parse_keyring_ids(payloads['keyring'])
    (directory / 'available-key-ids.json').write_text(json.dumps(sorted(keys)) + '\n')
    return census, keys


def write_runtime_routes(directory, receipt, current_roots):
    """Prepare routes only after the export covers all previously served CSVs."""
    index = directory / 'receipt-routes.json'
    index.unlink(missing_ok=True)
    if json.loads((directory / 'receipt.json').read_text()) != receipt:
        raise ValueError(f'export receipt differs from {directory / "receipt.json"}')
    tables = {f'{name}.csv': row['csv_sha256'] for name, row in receipt['tables'].items()}
    exported = {path.relative_to(directory).as_posix() for path in directory.rglob('*.csv')}
    if exported != tables.keys() or not exported:
        raise ValueError(f'{directory}: export receipt/CSV set differs: {sorted(exported ^ tables.keys())}')
    previous = set()
    aliases = set()
    for root in current_roots:
        active = root / 'db2/active'
        previous.update(path.relative_to(active).as_posix() for path in active.rglob('*.csv'))
        aliases.update(name for name in RETAIL_ROOT_ALIASES if (root / name).is_file())
    missing = (previous | aliases) - exported
    if missing:
        raise ValueError(f'{directory}: cannot activate without routed CSVs {sorted(missing)}')
    for name, digest in tables.items():
        if sha(directory / name) != digest:
            raise ValueError(f'{directory / name}: CSV SHA-256 differs from export receipt')
    build = receipt['identity']['build']
    route = {'product': 'wow', 'receipt': f'db2/{build}/receipt.json'}
    document = {'tables': dict.fromkeys(sorted(tables), route), 'aliases': dict.fromkeys(sorted(aliases), route)}
    index.write_text(json.dumps(document, indent=2) + '\n')
    return index


def export_tables(args):
    definitions = validate_definitions(args.definitions, args.schema_commit)
    identity, roots = authenticate_install(args.install)
    output = args.output.resolve()
    for canonical in (args.engine / 'data', args.server / 'data'):
        if output.is_relative_to(canonical.resolve()):
            raise ValueError(f'output must be private, not {canonical}')
    directory = output / 'db2' / identity['build']
    raw = output / 'raw' / identity['build_key']
    directory.mkdir(parents=True, exist_ok=True)
    raw.mkdir(parents=True, exist_ok=True)
    tables = table_fdids(args.engine / 'data/community-listfile.csv', consumed_tables(args.engine, args.server, definitions))
    if SERVER_SCRIPTS != (args.server / 'scripts').resolve():
        raise ValueError(f'--server {args.server} is not the DB2 decoder checkout {SERVER_SCRIPTS.parent}; '
                         'set SIBLING_GAME_SERVER')
    key_paths = active_key_sources(args.install, args.engine / 'data', identity)
    key_payloads = {name: path.read_bytes() for name, path in key_paths.items()}
    census, available_keys = snapshot_key_census(output, identity, key_payloads)
    receipt = {'identity': identity, 'schema_commit': args.schema_commit, 'key_census': census,
               'tables': {}, 'unavailable': {}}
    pending = []
    for fdid in tables.values():
        expected = roots.get(fdid)
        source = raw / f'{fdid}.db2'
        if expected is not None and (not source.exists() or hashlib.md5(source.read_bytes()).digest() != expected):
            if source.exists():
                source.unlink()
            pending.append(str(fdid))
    result = subprocess.run([str(args.resolver), *pending, '-o', str(raw)], cwd=args.engine,
                            env={**os.environ, 'WOW_INSTALL_PATH': str(args.install), 'WOW_PRODUCT': 'wow',
                                 'ASSET_RESOLVER_DATA_DIR': str(args.engine / 'data'),
                                 'ASSET_RESOLVER_SHARED_DATA_DIR': str(args.engine / 'data'),
                                 'ASSET_RESOLVER_CACHE_DIR': str(args.resolver_cache)}, capture_output=True, text=True) if pending else None
    if result is not None:
        with (output / 'extraction.log').open('a') as log:
            log.write(result.stdout + result.stderr)
    for table, fdid in tables.items():
        definition = definitions / f'{table}.dbd'
        expected = roots.get(fdid)
        if expected is None:
            receipt['unavailable'][table] = {'fdid': fdid, 'reason': 'absent from active enUS local root'}
            continue
        source = raw / f'{fdid}.db2'
        if not source.exists():
            receipt['unavailable'][table] = {'fdid': fdid, 'reason': 'local extraction failed; see extraction.log'}
            continue
        data = source.read_bytes()
        authenticated = hashlib.md5(data).digest() == expected
        try:
            details = db2_dbd.export(data, definition, directory / f'{table}.csv', wdc, db2_casc,
                                     available_keys=available_keys)
            receipt['tables'][table] = {**details, 'fdid': fdid, 'db2_sha256': sha(source),
                                       'schema_sha256': sha(definition), 'csv_sha256': sha(directory / f'{table}.csv'),
                                       'content_authenticated': authenticated}
            print(f'{table}: {details}', flush=True)
        except (ValueError, IndexError, KeyError, struct.error) as error:
            receipt['unavailable'][table] = {'fdid': fdid, 'reason': str(error)}
            print(f'{table}: {error}', file=sys.stderr, flush=True)
    from closure_casc import installed_products
    active = [row for row in installed_products(args.install) if row['Product'] == 'wow']
    if len(active) != 1 or active[0]['Build Key'] != identity['build_key'] or active[0]['Version'] != identity['build']:
        raise ValueError('active install changed during DB2 export; private outputs have no valid receipt')
    if any(path.read_bytes() != key_payloads[name] for name, path in key_paths.items()):
        raise ValueError('TACT key inputs changed during DB2 export; private outputs have no valid receipt')
    (directory / 'receipt.json').write_text(json.dumps(receipt, indent=2) + '\n')
    (raw / 'receipt.json').write_text(json.dumps(receipt, indent=2) + '\n')
    (output / 'active-build.json').write_text(json.dumps(identity, indent=2) + '\n')
    print(f'exported {len(receipt["tables"])}; unavailable {len(receipt["unavailable"])}')
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('engine', 'server', 'definitions', 'output', 'resolver', 'resolver-cache'):
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--schema-commit', default=DBD_COMMIT, help='exact clean WoWDBDefs commit; recorded in receipts')
    parser.add_argument('--install', type=Path, default=Path('/syncthing/World of Warcraft'))
    args = parser.parse_args()
    receipt = export_tables(args)
    directory = args.output / 'db2' / receipt['identity']['build']
    write_runtime_routes(directory, receipt, (args.engine / 'data', args.server / 'data'))


if __name__ == '__main__':
    main()
