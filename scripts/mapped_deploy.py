#!/usr/bin/env python3
"""Generate local player manifests and packs without materializing the bundle."""

import argparse
import gzip
import hashlib
import json
import subprocess
import zlib
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

from launcher_packs import build_packs
from manifest_diff import diff_manifests
from player_bundle import (mapped_manifest, model_index_state, snapshot_sqlite_sources,
                           source_map, verify_model_index_state)
from verified_upload import upload_file


def identities(manifest):
    return {entry['path']: (entry['sha256'], entry['size']) for entry in manifest['files']}


def pack_ids(manifest):
    return {chunk['pack'] for entry in manifest['files'] for chunk in entry['chunks']}


def read_live_pack_manifest(root_path, index_path):
    root = json.loads(root_path.read_text())
    index = root.get('index', {})
    digest = index.get('sha256')
    if root.get('version') != 3 or not isinstance(digest, str) or len(digest) != 64:
        raise ValueError(f'Invalid live manifest-v3 root: {root_path}')
    if any(character not in '0123456789abcdef' for character in digest):
        raise ValueError(f'Invalid live pack index digest: {digest}')
    compressed_size = index.get('size')
    uncompressed_size = index.get('uncompressed_size')
    if index_path.stat().st_size != compressed_size:
        raise ValueError(f'Live pack index size differs from root: {index_path}')
    with index_path.open('rb') as source:
        actual_digest = hashlib.file_digest(source, 'sha256').hexdigest()
    if actual_digest != digest:
        raise ValueError(f'Live pack index digest differs from root: {index_path}')
    try:
        with gzip.open(index_path, 'rb') as source:
            body = source.read()
    except (OSError, EOFError, zlib.error) as error:
        raise ValueError(f'Cannot decompress live pack index: {index_path}') from error
    if len(body) != uncompressed_size:
        raise ValueError(f'Live pack index uncompressed size differs from root: {index_path}')
    manifest = json.loads(body)
    if manifest.get('version') != 2 or manifest.get('format_version') != 1:
        raise ValueError(f'Unsupported live pack manifest: {index_path}')
    return manifest


def build(root, generated, windows, output, pack_cache, previous_pack_manifest=None):
    output.mkdir(parents=True, exist_ok=True)
    manifest_path = output / 'manifest.json'
    previous = json.loads(manifest_path.read_text()) if manifest_path.exists() else {'files': []}
    index_state = model_index_state(root)
    sources = snapshot_sqlite_sources(source_map(root, generated, windows), output / 'sqlite-snapshots')
    verify_model_index_state(root, index_state)
    source_stats = {}
    manifest = mapped_manifest(sources, output / 'digest-cache.json', source_stats)
    verify_model_index_state(root, index_state)
    build_packs(root, pack_cache, manifest, source_map=sources, source_stats=source_stats,
                previous_manifest=previous_pack_manifest)
    upload, delete = diff_manifests(identities(previous), identities(manifest))
    (output / 'upload.txt').write_text(''.join(f'{name}\n' for name in upload))
    (output / 'delete.txt').write_text(''.join(f'{name}\n' for name in delete))
    manifest_path.write_text(json.dumps(manifest, indent=2, ensure_ascii=False))
    return sources, manifest


UPLOAD_WORKERS = 64


def publish(sources, manifest, live, output, pack_cache, destination, rclone='rclone',
            live_packs=None):
    upload, _ = diff_manifests(live, identities(manifest))
    entries = {entry['path']: entry for entry in manifest['files']}
    upload_some(sources, upload, entries, destination, rclone)
    headers = ['--header-upload', 'Cache-Control: no-cache']
    subprocess.run([rclone, 'copyto', str(output / 'manifest.json'),
                    f'{destination}/manifest.json', *headers], check=True)
    # The file manifest has no chunk refs; the new pack index in the pack cache does.
    revision = json.loads((pack_cache / 'manifest-v3.json').read_text())
    index = pack_cache / 'indexes' / f"{revision['index']['sha256']}.json.gz"
    with gzip.open(index, 'rb') as source:
        pack_manifest = json.loads(source.read())
    pack_upload = sorted(pack_ids(pack_manifest) - set(live_packs or ()))
    pack_upload_path = output / 'pack-upload.txt'
    pack_upload_path.write_text(''.join(f'{name}\n' for name in pack_upload))
    if pack_upload:
        # Content-addressed pack names make this list the only set a build can add.
        subprocess.run([rclone, 'copy', str(pack_cache / 'packs'), f'{destination}/packs',
                        '--files-from', str(pack_upload_path), '--immutable', '--size-only',
                        '--transfers', '48', '--checkers', '16', '--low-level-retries', '20'],
                       check=True)
        subprocess.run([rclone, 'check', str(pack_cache / 'packs'), f'{destination}/packs',
                        '--files-from', str(pack_upload_path), '--one-way', '--size-only',
                        '--checkers', '16', '--low-level-retries', '20'], check=True)
    subprocess.run([rclone, 'copyto', str(index),
                    f"{destination}/indexes/{index.name}", '--immutable'], check=True)
    subprocess.run([rclone, 'copyto', str(pack_cache / 'manifest-v2.json'),
                    f'{destination}/manifest-v2.json', *headers], check=True)
    subprocess.run([rclone, 'copyto', str(pack_cache / 'manifest-v3.json'),
                    f'{destination}/manifest-v3.json', *headers], check=True)


def upload_some(sources, upload, entries, destination, rclone):
    """Upload the changed files concurrently: a data publish is ~190k small files, and one
    sequential rclone rcat per file takes days."""
    done = 0
    with ThreadPoolExecutor(max_workers=UPLOAD_WORKERS) as pool:
        futures = {pool.submit(upload_file, sources[name], destination, entries[name], rclone): name
                   for name in upload}
        try:
            for future in as_completed(futures):
                future.result()
                done += 1
                if done % 5000 == 0:
                    print(f'uploaded {done}/{len(upload)}', flush=True)
        except BaseException:
            for pending in futures:
                pending.cancel()
            raise
    print(f'uploaded {done}/{len(upload)}', flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', required=True, type=Path)
    parser.add_argument('--generated', required=True, type=Path)
    parser.add_argument('--windows-artifacts', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('--pack-cache', required=True, type=Path)
    parser.add_argument('--destination', help='publish to this rclone remote')
    parser.add_argument('--live-manifest', type=Path)
    parser.add_argument('--live-pack-root', type=Path)
    parser.add_argument('--live-pack-index', type=Path)
    args = parser.parse_args()
    if bool(args.live_pack_root) != bool(args.live_pack_index):
        parser.error('--live-pack-root and --live-pack-index must be used together')
    previous_pack_manifest = (
        read_live_pack_manifest(args.live_pack_root, args.live_pack_index)
        if args.live_pack_root else None
    )
    sources, manifest = build(args.root, args.generated, args.windows_artifacts, args.output,
                              args.pack_cache, previous_pack_manifest)
    if args.destination:
        live = identities(json.loads(args.live_manifest.read_text())) if args.live_manifest and args.live_manifest.exists() else {}
        publish(sources, manifest, live, args.output, args.pack_cache, args.destination,
                live_packs=pack_ids(previous_pack_manifest) if previous_pack_manifest else set())
    else:
        print(f'Generated manifests for {len(sources)} files; no publication performed')


if __name__ == '__main__':
    main()
