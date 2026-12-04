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
    identity, sources = authenticated_cache_sources(graph, original)
    old_sha = sha256(original)
    importer_sha = sha256(importer)
    scratch.mkdir(parents=True, exist_ok=False)
    for relative, expected in sources.items():
        dest = scratch / relative
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(data / relative, dest)
        if sha256(dest) != expected:
            raise ValueError(f"source changed while staging: {relative}")
    relative_receipt = Path("db2") / identity["build"] / "receipt.json"
    shutil.copy2(data / relative_receipt, scratch / relative_receipt)
    (scratch / "db2/active").symlink_to(identity["build"], target_is_directory=True)
    env = dict(os.environ)
    env.pop("GAME_ENGINE_CACHE_DIR", None)
    subprocess.run([str(importer), str(scratch)], env=env, check=True)
    rebuilt = scratch / cache_relative
    if sha256(rebuilt) != old_sha or sha256(original) != old_sha:
        raise ValueError(f"{cache_relative} is not byte-identical to fresh import")
    if sha256(importer) != importer_sha or any(
        sha256(scratch / path) != expected or sha256(data / path) != expected
        for path, expected in sources.items()
    ):
        raise ValueError("importer or source changed during the rebuild")
    current_identity, current_sources = authenticated_cache_sources(graph, original)
    if current_identity != identity or current_sources != sources:
        raise ValueError("export identity changed during the rebuild")
    receipt = {
        "version": 1,
        "identity": identity,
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
