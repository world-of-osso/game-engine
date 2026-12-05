#!/usr/bin/env python3
"""Integration gate: actual stager acceptance through the production NativeSound decoder."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from stage_existing_asset_receipts import qualify_native_mp3


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('data', 'scratch', 'godot-bin', 'godot-project'):
        parser.add_argument('--' + name, type=Path, required=True)
    args = parser.parse_args()
    reference = json.loads(Path(__file__).with_name('fixtures').joinpath('native_padded_mp3.json').read_text())
    original = (args.data / reference[0]['path']).read_bytes()
    sync = b'\xff\xfb\x90\x00'
    private = b'test\0' + sync
    frame = b'PRIV' + len(private).to_bytes(4, 'big') + b'\0\0' + private
    id3 = b'ID3\x03\0\0' + bytes((0, 0, 0, len(frame))) + frame
    cases = [
        ('bare-header', sync, False),
        ('id3-only', b'ID3 metadata', False),
        ('ogg-prefix', b'OggS' + original, False),
        ('flac-prefix', b'fLaC' + original, False),
        ('empty', b'', False),
        ('all-zero', bytes(1024), False),
        ('false-sync-before-valid', sync + bytes(100) + original, True),
        ('id3-priv-before-valid', id3 + original, True),
    ]
    with tempfile.TemporaryDirectory(dir=args.scratch) as temp:
        root = Path(temp)
        rows = []
        for label, raw, accepted in cases:
            path = root / (label + '.mp3')
            path.write_bytes(raw)
            rows.append((label, path, hashlib.sha256(raw).hexdigest(), accepted, None))
        for item in reference:
            rows.append((item['path'], args.data / item['path'], item['sha256'], True, item))
        data_root = Path(os.path.commonpath([str(path.resolve()) for _, path, _, _, _ in rows]))
        classified = []
        for label, path, digest, _, _ in rows:
            assert hashlib.file_digest(path.open('rb'), 'sha256').hexdigest() == digest, label
            classified.append({'type': 'mp3', 'status': 'staged', 'path': str(path.resolve().relative_to(data_root)),
                               'canonical_sha256': digest, 'receipt': {'path': label}})
        options = SimpleNamespace(godot_bin=args.godot_bin, godot_project=args.godot_project,
                                  package=args.scratch / 'dummy-package')
        log = qualify_native_mp3(classified, data_root, options)
        (args.scratch / 'native-mp3-parity-process.log').write_text(log)
        result = []
        for (label, _, _, expected, reference_row), evidence in zip(rows, classified, strict=True):
            accepted = evidence['status'] == 'staged'
            assert accepted == expected, (label, expected, evidence)
            assert ('receipt' in evidence) == accepted, (label, evidence)
            if reference_row is not None:
                rate = round(reference_row['frames'] * 1152 / evidence['native_mp3_decode']['decoded_seconds'])
                assert rate == reference_row['sample_rate'], (label, rate)
            result.append({'case': label, 'expected': expected, 'accepted': accepted, 'native_result': evidence['native_mp3_decode']})
        (args.scratch / 'native-mp3-parity-results.json').write_text(json.dumps(result, indent=2)+'\n')
        print(f'PASS: {len(cases)} synthetic cases and {len(reference)} exact real payloads through the same native stager admission')


if __name__ == '__main__':
    main()
