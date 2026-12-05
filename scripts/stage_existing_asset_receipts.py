#!/usr/bin/env python3
"""Stage only generic receipts for present flat assets authenticated by exact local roots."""
import argparse
from collections import Counter, defaultdict
from contextlib import ExitStack, closing
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

from apply_mount_model_assets import index_hashes, sha
from classify_pinned_census_frontier import routed_table
from closure_casc import encoding_keys
from closure_extract import runtime_path
from closure_nonmodel_receipts import family, valid_file_identity
from stage_pinned_asset_gaps import LEDGER, PIN, BUILD, add_artifact, check_format, connect, lookup

HIST = 'dcfc90fffd79ba00406ae46f5f657592'
BUILDS = {PIN: BUILD, HIST: '12.1.0.69933'}
ROOT_TABLES = (
    (re.compile(r'Map \d+ WdtFileDataID'), 'Map'),
    (re.compile(r'game object template \d+ display \d+'), 'GameObjectDisplayInfo'),
    (re.compile(r'spell \d+ (SpellIconFileID|ActiveIconFileID)'), 'SpellXSpellVisual'),
    (re.compile(r'footstep selector .*'), 'SoundKitEntry'),
)


def route_key(data, table):
    route = routed_table(data, 'wow', table)
    receipt = json.loads((data / route['receipt']).read_text())['tables'][table]
    if sha(data / 'db2/active' / (table + '.csv')) != receipt['csv_sha256']:
        raise ValueError(f'{table}: runtime CSV differs from its routed receipt')
    if not (receipt.get('content_authenticated') or receipt.get('readable_section_policy')):
        raise ValueError(f'{table}: routed receipt is not authenticated')
    return route['build_key']


def authored_keys(row, routes):
    keys = {row['asset_build_key']} if row.get('asset_build_key') else set()
    for edge in row['source_edges']:
        if edge['parent_fdid']:
            if edge['parent_product'] != 'wow':
                raise ValueError(f'parent product mismatch: {edge}')
            if edge['parent_build_key']:
                keys.add(edge['parent_build_key'])
            continue
        reason = edge['reason']
        for pattern, table in ROOT_TABLES:
            if pattern.fullmatch(reason):
                keys.add(routes[table])
                break
        else:
            # The old horizon seed is a named listfile path, not an authored
            # FDID from a source DB2 row. It has no build route.
            if row['type'] != 'wdl' or not re.fullmatch(r'map \d+ wdl', reason):
                raise ValueError(f'unmapped root source: {reason}')
    return keys


def select_source(roots, md5, authored):
    """An explicit source is mandatory and never substituted after failure."""
    if len(authored) > 1:
        return None, 'multiple_authored_builds'
    if authored:
        key = next(iter(authored))
        if key not in BUILDS:
            return None, 'unsupported_authored_build'
        choices = [key]
    else:
        choices = [PIN, HIST]
    for key in choices:
        result = roots.get(key)
        if result and result[0] == md5:
            return key, 'authored_build' if authored else 'matched_generic_source'
    return None, 'authored_content_mismatch' if authored else 'no_matching_content_key'


def native_mp3_acceptance(paths, godot_bin, project, scratch_parent):
    """Use the production NativeSound decoder, including format precedence."""
    if not paths:
        return [], ''
    if godot_bin is None or project is None:
        raise ValueError('MP3 receipts require --godot-bin and --godot-project for native decode')
    with tempfile.TemporaryDirectory(dir=scratch_parent, prefix='mp3-native-') as directory:
        root = Path(directory)
        (root / 'music').mkdir()
        links = ['fdid,a,enabled,b,c,d,e,f,g,area_id,h,i\n']
        for index, path in enumerate(paths, 1):
            (root / 'music' / f'{index}.mp3').symlink_to(path.resolve(strict=True))
            links.append(f'{index},0,1,0,0,0,0,0,0,{index},0,0\n')
        (root / 'music_zone_links.csv').write_text(''.join(links))
        (root / 'music_manifest.csv').write_text('fdid,extracted,wow_path,area_ids\n')
        env = {**os.environ, 'GAME_ENGINE_MP3_RECEIPT_FIXTURE': str(root),
               'GAME_ENGINE_MP3_RECEIPT_COUNT': str(len(paths))}
        for name in ('XDG_DATA_HOME', 'XDG_CONFIG_HOME', 'XDG_CACHE_HOME'):
            path = root / name.lower()
            path.mkdir()
            env[name] = str(path)
        command = [str(godot_bin), '--headless', '--audio-driver', 'Dummy', '--path', str(project),
                   '-s', 'res://tests/native_mp3_receipt_acceptance.gd']
        result = subprocess.run(command, env=env, capture_output=True, text=True, timeout=max(120, len(paths)))
        log = result.stdout + result.stderr
        if result.returncode:
            raise ValueError(f'native MP3 verification failed ({result.returncode}): {log[-4000:]}')
        rows = [json.loads(line) for line in (root / 'results.jsonl').open()]
        if [r['index'] for r in rows] != list(range(1, len(paths) + 1)):
            raise ValueError('incomplete native MP3 verification result')
        return rows, log


def qualify_native_mp3(classified, data, args):
    selected = [r for r in classified if r['type'] == 'mp3' and r['status'] == 'staged']
    paths = [runtime_path(data, r['path']) for r in selected]
    rows, log = native_mp3_acceptance(paths, args.godot_bin, args.godot_project, args.package.parent)
    for result, path, native in zip(selected, paths, rows, strict=True):
        if sha(path) != result['canonical_sha256']:
            raise ValueError(f'{path}: payload changed during native MP3 verification')
        result['native_mp3_decode'] = native
        if not (native['accepted'] and native['exact_bytes'] and native['decoded_seconds'] > 0):
            result.update(status='format_rejected', error='production loader rejected MP3')
            del result['receipt']
    return log


def asset_identity(row):
    if (not row['present'] or row['identity_status'] != 'unverified' or
            row['requested_product'] != 'wow' or row['receipt_selected'] or
            len(row['locations']) != 1 or len(row['present_files']) != 1):
        raise ValueError(f'not a single present-unverified Retail flat identity: {row["fdid"]}')
    path = row['locations'][0]
    if row['present_files'][0]['path'] != path or not family(row['type']):
        raise ValueError(f'invalid flat asset location: {path}')
    return ('wow', row['fdid'], family(row['type']), path)


def census_rows(path):
    rows = {}
    with path.open() as stream:
        for line in stream:
            row = json.loads(line)
            key = asset_identity(row)
            if key in rows:
                raise ValueError(f'duplicate flat identity: {key}')
            rows[key] = row
    return rows


def relevant_receipts(ledger, wanted):
    result = defaultdict(list)
    with ledger.open() as stream:
        for line in stream:
            record = json.loads(line)
            key = (record.get('product'), record.get('fdid'), family(record.get('type')), record.get('path'))
            if key in wanted:
                result[key].append(record)
    return result


def inspect_asset(row, records, data, roots, routes):
    key = asset_identity(row)
    path = runtime_path(data, key[3])
    raw = path.read_bytes()
    size, md5, sha256 = len(raw), hashlib.md5(raw).hexdigest(), hashlib.sha256(raw).hexdigest()
    expected = row['present_files'][0]
    if (size, sha256) != (expected['size'], expected['sha256']):
        raise ValueError(f'{path}: current payload differs from frozen census')
    evidence = {'fdid': key[1], 'type': row['type'], 'path': key[3], 'size': size,
                'canonical_sha256': sha256, 'canonical_md5': md5}
    if any(valid_file_identity(r) and (r['size'], r['sha256'], r['content_key']) == (size, sha256, md5) for r in records):
        if row['type'] != 'wdl':
            raise ValueError(f'{path}: unexpected already-verified non-WDL identity')
        return dict(evidence, status='already_verified_wdl')
    authored = authored_keys(row, routes)
    candidates = {key: lookup(roots[key], row['fdid']) for key in authored if key in roots}
    if not authored:
        candidates[PIN] = lookup(roots[PIN], row['fdid'])
        if not candidates[PIN] or candidates[PIN][0] != md5:
            candidates[HIST] = lookup(roots[HIST], row['fdid'])
    build, selection = select_source(candidates, md5, authored)
    evidence.update(authored_build_keys=sorted(authored), candidate_roots=candidates, selection=selection)
    if not build:
        return dict(evidence, status=selection)
    ck, ek = candidates[build]
    try:
        # MP3 admission requires the batch production decoder after root and
        # encoding authentication, not a Python approximation of its header gate.
        if row['type'] != 'mp3':
            check_format(raw, row['type'], ck)
    except ValueError as error:
        return dict(evidence, status='format_rejected', error=str(error))
    receipt = {'product': 'wow', 'actual_build': BUILDS[build], 'version': BUILDS[build], 'build_config': build,
               'fdid': row['fdid'], 'type': row['type'], 'path': key[3], 'size': size, 'content_key': ck,
               'encoding_key': ek, 'sha256': sha256, 'disposition': 'verified_existing'}
    return dict(evidence, status='candidate', receipt=receipt)


def qualify_encoding(evidence, encoding):
    if evidence['status'] != 'candidate':
        return
    receipt = evidence['receipt']
    entry = encoding[receipt['build_config']].get(bytes.fromhex(receipt['content_key']))
    if not entry or entry[0] != receipt['size'] or bytes.fromhex(receipt['encoding_key']) not in entry[1]:
        evidence.update(status='encoding_mismatch')
        del evidence['receipt']
        return
    evidence.update(status='staged', encoding_size=entry[0])


def stage(args):
    data, package = args.data, args.package
    old = data / LEDGER
    if sha(old) != args.ledger_sha256:
        raise ValueError('canonical ledger changed since census; rebase input')
    inputs = index_hashes(data)
    routes = {table: route_key(data, table) for _, table in ROOT_TABLES}
    rows = census_rows(args.inventory)
    records = relevant_receipts(old, rows)
    source_paths = {key: args.cache / 'wow' / key / 'schema-2' for key in BUILDS}
    source_hashes = {key: {name: sha(path / name) for name in ('resolution.sqlite', 'encoding.bin')} for key, path in source_paths.items()}
    wanted = defaultdict(set)
    classified = []
    with ExitStack() as stack:
        roots = {key: stack.enter_context(closing(connect(path / 'resolution.sqlite'))) for key, path in source_paths.items()}
        for key, row in rows.items():
            result = inspect_asset(row, records[key], data, roots, routes)
            classified.append(result)
            if result['status'] == 'candidate':
                r = result['receipt']
                wanted[r['build_config']].add(bytes.fromhex(r['content_key']))
    encoding = {key: encoding_keys((source_paths[key] / 'encoding.bin').read_bytes(), keys) for key, keys in wanted.items()}
    for result in classified:
        qualify_encoding(result, encoding)
    native_log = qualify_native_mp3(classified, data, args)
    if source_hashes != {key: {name: sha(path / name) for name in ('resolution.sqlite', 'encoding.bin')} for key, path in source_paths.items()}:
        raise ValueError('exact source inputs changed during authentication')
    package.mkdir(exist_ok=False)
    proof = package / '_proof'; proof.mkdir()
    if native_log:
        (proof / 'native-mp3-decode.log').write_text(native_log)
    new = package / LEDGER; new.parent.mkdir()
    shutil.copyfile(old, new)
    if sha(new) != args.ledger_sha256 or sha(old) != args.ledger_sha256:
        raise ValueError('canonical ledger changed during snapshot')
    counts = Counter()
    with new.open('a') as ledger, (proof / 'classifications.jsonl').open('w') as out:
        for result in classified:
            counts[(result['type'], result['status'])] += 1
            if result['status'] == 'staged':
                ledger.write(json.dumps(result['receipt'], sort_keys=True) + '\n')
            out.write(json.dumps(result, separators=(',', ':')) + '\n')
    if not any(status == 'staged' for _, status in counts):
        raise ValueError('no newly authenticated receipts')
    artifacts = []
    add_artifact(artifacts, package, data, new, args.ledger_sha256)
    manifest = {'canonical_data': str(data), 'package': str(package), 'expected_index_inputs': inputs,
                'artifacts': artifacts, 'added_bytes': 0}
    (package / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    source_identity = {'builds': BUILDS, 'source_hashes': source_hashes,
                       'inventory_sha256': sha(args.inventory), 'census_manifest_sha256': args.census_sha256,
                       'ledger_before_sha256': args.ledger_sha256, 'authored_table_routes': routes}
    if native_log:
        source_identity['native_mp3_decoder'] = {
            'godot_bin': str(args.godot_bin), 'godot_sha256': sha(args.godot_bin),
            'project': str(args.godot_project),
            'extension_descriptor_sha256': sha(args.godot_project / 'game_engine.gdextension'),
            'debug_extension_sha256': sha(args.godot_project.parent / 'target/debug/libgame_engine_godot.so'),
            'fixture_sha256': sha(args.godot_project / 'tests/native_mp3_receipt_acceptance.gd'),
        }
    (proof / 'source-identities.json').write_text(json.dumps(source_identity, indent=2) + '\n')
    summary = {f'{kind}:{status}': value for (kind, status), value in sorted(counts.items())}
    (proof / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
    print(json.dumps(summary, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('inventory', 'data', 'cache', 'package'):
        parser.add_argument('--' + name, type=Path, required=True)
    for name in ('ledger-sha256', 'census-sha256'):
        parser.add_argument('--' + name, required=True)
    parser.add_argument('--godot-bin', type=Path)
    parser.add_argument('--godot-project', type=Path)
    stage(parser.parse_args())


if __name__ == '__main__':
    main()
