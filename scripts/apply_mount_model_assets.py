#!/usr/bin/env python3
"""Validate a staged Mount Journal package; only --apply publishes canonical files."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
import sys
import tempfile


def sha(path):
    digest = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(block)
    return digest.hexdigest()


def index_hashes(data):
    cache = data / 'cache'
    paths = [cache / 'model-asset-index.json', *sorted(cache.glob('model-asset-index-*.json'))]
    return {path.name: sha(path) for path in paths if path.exists()}


def validate(package):
    plan = json.loads((package / 'manifest.json').read_text())
    canonical = Path(plan['canonical_data'])
    if index_hashes(canonical) != plan['expected_index_inputs']:
        raise ValueError('canonical receipt inputs changed; rebase package')
    targets = set()
    for artifact in plan['artifacts']:
        relative = Path(artifact['path'])
        if relative.is_absolute() or '..' in relative.parts:
            raise ValueError(f'unsafe artifact path: {relative}')
        source, target = package / relative, canonical / relative
        destination = target.resolve()
        if destination in targets:
            raise ValueError(f'duplicate canonical artifact destination: {target}')
        targets.add(destination)
        if sha(source) != artifact['source_sha256'] or source.stat().st_size != artifact['bytes']:
            raise ValueError(f'source hash/size changed: {source}')
        before = sha(target) if target.exists() else None
        if before != artifact['expected_before_sha256']:
            raise ValueError(f'canonical before hash changed: {target}: {before}')
        if relative.suffix == '.sqlite':
            with sqlite3.connect(source.resolve().as_uri() + '?mode=ro', uri=True) as db:
                if db.execute('PRAGMA integrity_check').fetchone() != ('ok',):
                    raise ValueError(f'invalid SQLite: {source}')
            if target.exists():
                with sqlite3.connect(source.resolve().as_uri() + '?mode=ro', uri=True) as new, sqlite3.connect(target.resolve().as_uri() + '?mode=ro', uri=True) as old:
                    tables = old.execute("SELECT name FROM sqlite_master WHERE type='table' AND name!='source_files'")
                    for (table,) in tables:
                        quoted = '"' + table.replace('"', '""') + '"'
                        if not set(old.execute('SELECT * FROM ' + quoted)) <= set(new.execute('SELECT * FROM ' + quoted)):
                            raise ValueError(f'canonical rows lost: {relative}: {table}')
    print(f'VALIDATED {len(plan["artifacts"])} artifacts; no canonical mutation')
    return plan


def check_before(target, expected):
    before = sha(target) if target.exists() else None
    if before != expected:
        raise ValueError(f'canonical before hash changed during apply: {target}')


def back_up_artifacts(artifacts, canonical, backup):
    records = {}
    for artifact in artifacts:
        relative = artifact['path']
        target = canonical / relative
        expected = artifact['expected_before_sha256']
        check_before(target, expected)
        saved = None
        link = target.readlink() if target.is_symlink() else None
        if expected is not None:
            saved = backup / relative
            saved.parent.mkdir(parents=True, exist_ok=True)
            with saved.open('xb') as out, target.open('rb') as original:
                shutil.copyfileobj(original, out)
            if sha(saved) != expected:
                raise ValueError(f'backup hash differs: {target}')
        records[target] = (saved, link, expected)
    return records


def stage_copy(source, target, expected):
    target.parent.mkdir(parents=True, exist_ok=True)
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(dir=target.parent, prefix='.mount-model-assets-', delete=False) as out:
            temporary = Path(out.name)
            with source.open('rb') as original:
                shutil.copyfileobj(original, out)
            out.flush()
            os.fsync(out.fileno())
        if sha(temporary) != expected:
            raise ValueError(f'copy hash differs: {source}')
        return temporary
    except BaseException:
        if temporary is not None:
            temporary.unlink(missing_ok=True)
        raise


def restore_published(published, records):
    for target in reversed(published):
        saved, link, expected = records[target]
        current_link = target.readlink() if target.is_symlink() else None
        before = sha(target) if target.exists() else None
        if current_link == link and before == expected:
            continue
        if link is not None:
            target.unlink()
            target.symlink_to(link)
        elif saved is None:
            target.unlink()
        else:
            temporary = stage_copy(saved, target, expected)
            try:
                temporary.replace(target)
            finally:
                temporary.unlink(missing_ok=True)


def report_failed_rollback(canonical, artifacts, records, backup):
    print(f'ROLLBACK FAILED; recovery backups: {backup}', file=sys.stderr)
    for artifact in artifacts:
        target = canonical / artifact['path']
        saved, _, before = records[target]
        try:
            actual = sha(target) if target.exists() else None
            if actual == before == artifact['source_sha256']:
                state = 'old/new (identical bytes)'
            elif actual == before:
                state = 'old'
            elif actual == artifact['source_sha256']:
                state = 'new'
            else:
                state = f'other ({actual})'
        except OSError as error:
            state = f'unreadable ({error})'
        print(f'  {state}: {target}; backup: {saved if saved is not None else "none (original absent)"}', file=sys.stderr)


def publish(package):
    plan = validate(package)
    canonical = Path(plan['canonical_data'])
    artifacts = plan['artifacts']
    backup = package.parent / f'{package.name}-canonical-before'
    # Exclusive package-specific recovery directory, before even staging files.
    backup.mkdir(exist_ok=False)
    records = back_up_artifacts(artifacts, canonical, backup)
    staged, published = [], []
    try:
        for artifact in artifacts:
            target = canonical / artifact['path']
            temporary = stage_copy(package / artifact['path'], target, artifact['source_sha256'])
            staged.append((temporary, target, artifact))
        for _, target, artifact in staged:
            check_before(target, artifact['expected_before_sha256'])
        for temporary, target, artifact in staged:
            check_before(target, artifact['expected_before_sha256'])
            # Record the attempt before rename, including an interrupt after the rename.
            published.append(target)
            temporary.replace(target)
        for _, target, artifact in staged:
            if sha(target) != artifact['source_sha256']:
                raise ValueError(f'published hash differs: {target}')
    except BaseException as failure:
        try:
            restore_published(published, records)
        except BaseException as rollback:
            report_failed_rollback(canonical, artifacts, records, backup)
            raise BaseExceptionGroup(f'publication and rollback failed; recovery data: {backup}', [failure, rollback]) from failure
        raise
    finally:
        for temporary, _, _ in staged:
            temporary.unlink(missing_ok=True)
    print(f'PUBLISHED {len(artifacts)} artifacts; backup: {backup}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--package', type=Path, default=Path(__file__).parent / 'cache-package')
    parser.add_argument('--apply', action='store_true')
    args = parser.parse_args()
    if args.apply:
        publish(args.package)
    else:
        validate(args.package)


if __name__ == '__main__':
    main()
