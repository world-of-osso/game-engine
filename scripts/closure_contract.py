"""Read the local selector contract exported by the native client."""

from functools import cache
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REGENERATE = (
    "python3 scripts/engine-build.py --build-host native --test "
    "-p game-engine-godot --lib export_asset_closure_contract -- --ignored"
)


@cache
def load_contract(root=ROOT):
    path = root / "target/asset-closure-contract.json"
    try:
        contract = json.loads(path.read_text())
        sources = contract["source_sha256"]
        columns = contract["voice_columns"]
        types = contract["renderable_game_object_types"]
        if not isinstance(sources, dict) or not sources:
            raise ValueError("missing Rust source hashes")
        if not isinstance(columns, list) or not columns or not all(
            isinstance(column, str) and column for column in columns
        ):
            raise ValueError("invalid voice columns")
        if not isinstance(types, list) or not types or not all(
            type(kind) is int and 0 <= kind <= 255 for kind in types
        ):
            raise ValueError("invalid game-object types")
        for relative, expected in sources.items():
            actual = hashlib.sha256((root / relative).read_bytes()).hexdigest()
            if actual != expected:
                raise ValueError(f"stale Rust source: {relative}")
    except (OSError, ValueError, TypeError, KeyError) as error:
        raise ValueError(
            f"Cannot load native asset-closure contract {path}: {error}. "
            f"Regenerate it from the engine checkout: {REGENERATE}"
        ) from error
    contract["voice_columns"] = tuple(columns)
    contract["renderable_game_object_types"] = frozenset(types)
    return contract
