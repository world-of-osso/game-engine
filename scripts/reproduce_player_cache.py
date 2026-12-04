#!/usr/bin/env python3
"""Produce a diagnostic receipt for a byte-identical Retail appearance-cache rebuild."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess

from closure_cache_receipts import PLAYER_CACHES, authenticated_cache_sources
from closure_receipts import ReceiptClosure


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def reproduce(data, scratch, importer, cache_relative):
    data, scratch, importer = (path.resolve() for path in (data, scratch, importer))
    if scratch == data or scratch.is_relative_to(data):
        raise ValueError("scratch must be a separate diagnostic data root")
    graph = ReceiptClosure(data, {}, "wow", "active")
    original = data / cache_relative
    sources = authenticated_cache_sources(graph, original)
    old_sha = sha256(original)
    importer_sha = sha256(importer)
    scratch.mkdir(parents=True, exist_ok=False)
    proofs = {source['receipt'] for source in sources.values()} | {'db2/active/receipt-routes.json'}
    for relative in sorted(set(sources) | proofs):
        dest = scratch / relative
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(data / relative, dest)
        if relative in sources and sha256(dest) != sources[relative]['sha256']:
            raise ValueError(f'source changed while staging: {relative}')
    env = dict(os.environ)
    env.pop("GAME_ENGINE_CACHE_DIR", None)
    subprocess.run([str(importer), str(scratch)], env=env, check=True)
    rebuilt = scratch / cache_relative
    if sha256(rebuilt) != old_sha or sha256(original) != old_sha:
        raise ValueError(f"{cache_relative} is not byte-identical to fresh import")
    if sha256(importer) != importer_sha or any(
        sha256(scratch / path) != source['sha256'] or sha256(data / path) != source['sha256']
        for path, source in sources.items()
    ):
        raise ValueError("importer or source changed during the rebuild")
    if authenticated_cache_sources(graph, original) != sources:
        raise ValueError("export identity changed during the rebuild")
    receipt = {
        "version": 2,
        "cache_path": cache_relative,
        "cache_sha256": old_sha,
        "rebuilt_cache_sha256": sha256(rebuilt),
        "importer_sha256": importer_sha,
        "sources": sources,
    }
    path = rebuilt.with_name(rebuilt.name + ".receipt.json")
    with path.open("x") as stream:
        json.dump(receipt, stream, indent=2, sort_keys=True)
        stream.write("\n")
    return path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data", type=Path, required=True)
    parser.add_argument("--scratch", type=Path, required=True)
    parser.add_argument("--importer", type=Path, required=True)
    parser.add_argument("--cache", choices=PLAYER_CACHES, required=True)
    args = parser.parse_args()
    print(reproduce(args.data, args.scratch, args.importer, args.cache))


if __name__ == "__main__":
    main()
