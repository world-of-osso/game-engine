#!/usr/bin/env python3
"""Stage exact frozen local-CASC census gaps, not active-build substitutions.

The raw directory must be the output of model_asset_frozen_extract with the
recorded resolution. Package validation is independent of extractor success.
"""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
import struct

from apply_mount_model_assets import index_hashes, sha
from closure_casc import encoding_keys, installed_products, load_indices
from closure_extract import runtime_path
from import_forever_skyborne import validate_magic
from import_model_asset_chains import create_asset_receipt
from model_asset_publication import validate_staged_fragment

PIN = '88d5e8ef05ec5a8446cdec93d142d7c6'
BUILD = '12.1.5.70448'
BETA = '842b2e5d11f8d6fe257a5b73bd5cf6c6'
FLOOR = 165 * 2**30
LEDGER = 'provenance/closure-extract.jsonl'


def connect(path):
    return sqlite3.connect(path.as_uri() + '?mode=ro&immutable=1', uri=True)


def lookup(db, fdid):
    result = db.execute('SELECT content_key, encoding_key FROM resolution WHERE fdid=?', (fdid,)).fetchone()
    return tuple(value.hex() for value in result) if result else None


def check_format(raw, kind, ck):
    if kind == 'adt':
        # ADT root/tex/obj companions share MVER version 18. Validate all
        # top-level chunk boundaries (the native parser also consumes them).
        if len(raw) < 12 or raw[:12] != b'REVM\x04\0\0\0\x12\0\0\0':
            raise ValueError(f'expected ADT MVER version 18, got {raw[:12].hex()}')
        offset = 0
        while offset < len(raw):
            if len(raw) - offset < 8:
                raise ValueError(f'truncated ADT chunk header at {offset}')
            size = struct.unpack_from('<I', raw, offset + 4)[0]
            offset += 8 + size
            if offset > len(raw):
                raise ValueError(f'ADT chunk exceeds file bounds: {offset} > {len(raw)}')
    elif kind in {'wdt', 'wdl'}:
        if len(raw) < 12 or raw[:12] != b'REVM\x04\0\0\0\x12\0\0\0':
            raise ValueError(f'expected {kind} MVER version 18, got {raw[:12].hex()}')
    elif kind == 'ogg':
        if raw[:4] != b'OggS':
            raise ValueError(f'expected OggS, got {raw[:4].hex()}')
    else:
        validate_magic(raw, kind, ck)


def classify_rejection(kind, header, decoded_md5, content_key):
    """Name a rejected payload's format only when its bytes are the authenticated content."""
    if decoded_md5 != content_key or kind != 'm2':
        return 'payload_validation_failed'
    if header[:4] == b'M3DT':
        return 'unsupported_m3dt'
    if header[:4] == b'REVM' and header[12:16] == b'DHOM':
        return 'm2_request_wmo_bytes'
    return 'payload_validation_failed'


def stage_payload(row, source, package, data, identity, size, ck, ek):
    raw = source.read_bytes()
    digest = hashlib.md5(raw).hexdigest()
    if (len(raw), digest) != (size, ck):
        raise ValueError(f'payload length/MD5 mismatch: {(len(raw), digest)} != {(size, ck)}')
    check_format(raw, row['type'], ck)
    paths = row['expected_paths']
    if len(paths) != 1:
        raise ValueError(f'expected one concrete runtime path: {paths}')
    path = paths[0]
    scoped = '<receipt-build-key>' in path or path.startswith('products/')
    if scoped:
        path = path.replace('<receipt-build-key>', PIN)
        relative = str(Path(path).relative_to(Path('products/wow') / PIN))
        record = create_asset_receipt(identity, row['fdid'], row['type'], relative, raw, ck)
    else:
        record = {'product': 'wow', 'actual_build': BUILD, 'version': BUILD, 'build_config': PIN,
                  'fdid': row['fdid'], 'type': row['type'], 'path': path, 'size': size,
                  'content_key': ck, 'encoding_key': ek, 'sha256': hashlib.sha256(raw).hexdigest(),
                  'disposition': 'extracted'}
    destination = runtime_path(package, record['path'])
    canonical = runtime_path(data, record['path'])
    if canonical.exists():
        if sha(canonical) != record['sha256']:
            raise ValueError(f'conflicting canonical payload: {record["path"]}')
        raise ValueError(f'canonical payload already exists; refresh census: {record["path"]}')
    if shutil.disk_usage(package).free < FLOOR:
        raise RuntimeError('disk admission floor reached')
    destination.parent.mkdir(parents=True, exist_ok=True)
    os.link(source, destination)
    return scoped, record


def absence(row, resolution, cache, install, active):
    product = row['requested_product']
    if row['class'] == 'absent_from_build':
        pinned = row['pinned_root']
        if (product, pinned['product'], pinned['build_key']) != ('wow', 'wow', PIN) or lookup(resolution, row['fdid']) is not None:
            raise ValueError('pinned root absence no longer agrees with census')
        candidate = row.get('current_root_candidate_only')
        if candidate and candidate.get('resolution_available'):
            key = candidate['build_key']
            db_path = cache / candidate['product'] / key / 'schema-2/resolution.sqlite'
            with connect(db_path) as db:
                result = lookup(db, row['fdid'])
            expected = (candidate['content_key'], candidate['encoding_key']) if candidate['present'] else None
            if result != expected:
                raise ValueError('recorded contemporary candidate differs from resolution')
        return {'status': 'absent_from_pinned_root', 'resolution_query': 'no FDID row',
                'contemporary_candidate': candidate}
    if (product, row['metadata_build']) != ('wow_classic_beta', '1.60.1.70205'):
        raise ValueError(f'unhandled unavailable source build: {product} {row["metadata_build"]}')
    config = install / 'Data/config' / BETA[:2] / BETA[2:4] / BETA
    resolutions = [cache / product / BETA / prefix / 'resolution.sqlite' for prefix in ('', 'schema-2')]
    if config.exists() or any(path.exists() for path in resolutions) or any(r['Product'] == product for r in active):
        raise ValueError('inactive build source state changed; exact source needs re-evaluation')
    return {'status': 'inactive_source_build_unavailable', 'build_key': BETA,
            'missing_config': str(config), 'missing_resolution_paths': list(map(str, resolutions)),
            'active_product_rows': [], 'substitution': False}


def add_artifact(artifacts, package, data, path, expected=None):
    relative = str(path.relative_to(package))
    target = data / relative
    if target.exists() and expected is None:
        raise ValueError(f'canonical artifact already exists: {relative}')
    artifacts.append({'path': relative, 'bytes': path.stat().st_size, 'source_sha256': sha(path),
                      'expected_before_sha256': expected})


def stage(args):
    package, data = args.package, args.data
    package.mkdir(exist_ok=False)
    proof = package / '_proof'
    proof.mkdir()
    rows = [json.loads(line) for line in args.inventory.open()]
    if len({(r['requested_product'], r['fdid'], r['type'], tuple(r['expected_paths'])) for r in rows}) != len(rows):
        raise ValueError('duplicate census gap identity')
    source_dir = args.resolution.parent
    identity = {'product': 'wow', 'build': BUILD, 'build_key': PIN,
                'resolution_sha256': sha(args.resolution),
                'extraction_source': 'exact frozen local CASC content/encoding key'}
    content_keys = {bytes.fromhex(r['pinned_root']['content_key']) for r in rows if r['class'] == 'locally_fixable'}
    encoding = encoding_keys((source_dir / 'encoding.bin').read_bytes(), content_keys)
    indices, archives, index_files = load_indices(args.install)
    active = list(installed_products(args.install))
    # Index hashes and old ledger bytes are publication preconditions.
    inputs = index_hashes(data)
    records, flats, artifacts = [], [], []
    counts = Counter()
    errors = {}
    for line in args.extract_log.open():
        if line.startswith('Frozen FDID '):
            fdid, _, error = line.removeprefix('Frozen FDID ').partition(':')
            errors[int(fdid)] = error.strip()
    with connect(args.resolution) as db, (proof / 'classifications.jsonl').open('w') as ledger:
        for row in rows:
            fdid, kind = row['fdid'], row['type']
            evidence = dict(row)
            if row['class'] != 'locally_fixable':
                evidence.update(absence(row, db, args.cache, args.install, active))
            else:
                pinned = row['pinned_root']
                if (row['requested_product'], pinned['product'], pinned['build_key']) != ('wow', 'wow', PIN):
                    raise ValueError(f'{fdid}: requested identity is not the pinned Retail product/build')
                ck, ek = lookup(db, fdid) or (None, None)
                if (ck, ek) != (pinned['content_key'], pinned['encoding_key']):
                    raise ValueError(f'{fdid}: resolution changed since census')
                size, keys = encoding[bytes.fromhex(ck)]
                if bytes.fromhex(ek) not in keys:
                    raise ValueError(f'{fdid}: recorded encoding key absent from pinned content entry')
                loc = indices.get(bytes.fromhex(ek)[:9])
                evidence.update(content_key=ck, encoding_key=ek, decoded_size=size,
                                local_idx_location=loc, archive_bytes=archives.get(loc[0]) if loc else None)
                source = args.raw / f'{fdid}.dat'
                if not source.is_file():
                    if fdid not in errors:
                        raise ValueError(f'{fdid}: missing extractor output and error')
                    evidence.update(status='local_archive_read_failed', error=errors[fdid])
                else:
                    with source.open('rb') as file:
                        header = file.read(32)
                    evidence.update(decoded_sha256=sha(source), decoded_header_hex=header.hex(),
                                    decoded_md5=hashlib.file_digest(source.open('rb'), 'md5').hexdigest())
                    try:
                        scoped, record = stage_payload(row, source, package, data, identity, size, ck, ek)
                    except ValueError as error:
                        status = classify_rejection(kind, header, evidence['decoded_md5'], ck)
                        evidence.update(status=status, error=str(error))
                    else:
                        (records if scoped else flats).append(record)
                        evidence.update(status='staged', receipt=record)
                        if scoped:
                            record.update(encoding_key=ek, local_archive_index_location=loc)
                        add_artifact(artifacts, package, data, package / record['path'])
            counts[(kind, evidence['status'])] += 1
            ledger.write(json.dumps(evidence, separators=(',', ':')) + '\n')
    if records:
        fragment = {'version': 1, 'assets': records, 'aliases': [], 'chains': [identity]}
        validate_staged_fragment(data, fragment)
        dst = package / 'cache' / args.fragment
        dst.parent.mkdir()
        dst.write_text(json.dumps(fragment, indent=2) + '\n')
        add_artifact(artifacts, package, data, dst)
    if flats:
        old, new = data / LEDGER, package / LEDGER
        new.parent.mkdir()
        with old.open('rb') as src, new.open('wb') as dst:
            shutil.copyfileobj(src, dst)
        before = sha(new)
        if before != sha(old):
            raise ValueError('canonical generic receipt ledger changed during snapshot')
        with new.open('a') as dst:
            for receipt in flats:
                dst.write(json.dumps(receipt, sort_keys=True) + '\n')
        add_artifact(artifacts, package, data, new, before)
    (proof / 'source-identities.json').write_text(json.dumps({'identity': identity, 'index_files': index_files,
        'extract_log_sha256': sha(args.extract_log), 'encoding_sha256': sha(source_dir / 'encoding.bin'),
        'inventory_sha256': sha(args.inventory)}, indent=2) + '\n')
    plan = {'canonical_data': str(data), 'package': str(package), 'expected_index_inputs': inputs,
            'artifacts': artifacts, 'added_bytes': sum(a['bytes'] for a in artifacts if a['expected_before_sha256'] is None)}
    (package / 'manifest.json').write_text(json.dumps(plan, indent=2) + '\n')
    summary = {f'{kind}:{status}': count for (kind, status), count in sorted(counts.items())}
    (proof / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
    print(json.dumps(summary, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('inventory', 'package', 'data', 'resolution', 'cache', 'install', 'raw', 'extract-log'):
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--fragment', required=True)
    stage(parser.parse_args())


if __name__ == '__main__':
    main()
