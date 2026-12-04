"""Qualify shipped Retail player appearance caches with exact rebuild receipts."""

from contextlib import closing
import json
import sqlite3

from closure_nonmodel_receipts import is_hex, record_input

CUSTOMIZATION_CACHE = "cache/customization-v6.sqlite"
CHAR_TEXTURE_CACHE = "cache/char_texture-v2.sqlite"
# customization_cache::import_customization_sources (Retail, including bone sets).
CUSTOMIZATION_TABLES = (
    "CharHairGeosets", "ChrCustomizationBoneSet", "ChrCustomizationCategory",
    "ChrCustomizationChoice", "ChrCustomizationElement", "ChrCustomizationGeoset",
    "ChrCustomizationMaterial", "ChrCustomizationOption", "ChrCustomizationSkinnedModel",
    "ChrModel", "ChrRaceXChrModel", "ChrRaces", "TextureFileData",
)
CHAR_TEXTURE_TABLES = (
    "CharComponentTextureLayouts", "CharComponentTextureSections", "ChrModelMaterial", "ChrModelTextureLayer",
)
# The compositor schema version is in the filename, not SQLite user_version.
PLAYER_CACHES = {
    CUSTOMIZATION_CACHE: (6, CUSTOMIZATION_TABLES, "customization_cache_reproduced"),
    CHAR_TEXTURE_CACHE: (0, CHAR_TEXTURE_TABLES, "char_texture_cache_reproduced"),
}


def active_identity(graph):
    path = graph.data / "db2/active/receipt.json"
    document = json.loads(path.read_text())
    identity = {name: document["identity"][name] for name in ("product", "build", "build_key")}
    build_parts = identity["build"].split(".")
    if (
        identity["product"] != "wow"
        or len(build_parts) != 4
        or not all(part.isdigit() and part.isascii() for part in build_parts)
        or not is_hex(identity["build_key"], 32)
    ):
        raise ValueError("expected an authenticated active Retail build identity")
    graph.input_file(path)
    return identity


def cache_source_keys(cache, version):
    with closing(sqlite3.connect(cache.resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
        if db.execute("PRAGMA user_version").fetchone() != (version,):
            raise ValueError(f"expected cache SQLite user_version {version}")
        return [row[0] for row in db.execute("SELECT source FROM source_files ORDER BY source")]


def authenticated_cache_sources(graph, cache):
    relative = str(cache.relative_to(graph.data))
    version, tables, _ = PLAYER_CACHES[relative]
    identity = active_identity(graph)
    directory = f"db2/{identity['build']}"
    versioned_receipt = graph.data / directory / "receipt.json"
    if versioned_receipt.read_bytes() != (graph.data / "db2/active/receipt.json").read_bytes():
        raise ValueError("active and build-relative export receipts differ")
    expected = {f"{directory}/{name}.csv": name for name in tables}
    if cache_source_keys(cache, version) != sorted(expected):
        raise ValueError("cache source path cohort differs from the Retail importer")
    sources = {}
    for relative, name in expected.items():
        path = graph.data / relative
        if not graph.verify_metadata(path, name, product="wow") or (
            graph.inputs[relative]["identity_status"] != "verified_export"
        ):
            raise ValueError(f"complete authenticated cache source unavailable: {relative}")
        sources[relative] = graph.inputs[relative]["sha256"]
    return identity, sources


def validate_reproduction_receipt(graph, cache, entry, document):
    relative = str(cache.relative_to(graph.data))
    if document["version"] != 1 or document["cache_path"] != relative:
        raise ValueError("invalid player appearance cache receipt identity")
    if (
        document["cache_sha256"] != entry["sha256"]
        or document["rebuilt_cache_sha256"] != entry["sha256"]
        or not is_hex(document["importer_sha256"], 64)
    ):
        raise ValueError("cache bytes differ from the recorded exact rebuild")
    identity, sources = authenticated_cache_sources(graph, cache)
    if document["identity"] != identity or document["sources"] != sources:
        raise ValueError("rebuild receipt source identity or hashes differ")
    return identity


def record_player_cache(graph, cache):
    relative = str(cache.relative_to(graph.data))
    if not cache.is_file():
        graph.issue("missing_metadata_file", relative)
        return
    graph.input_file(cache)
    receipt = cache.with_name(cache.name + ".receipt.json")
    if not graph.receipt_audit or graph.product != "wow" or relative not in PLAYER_CACHES or not receipt.is_file():
        graph.issue("unverified_cache_build", f"{relative}: source mtimes do not authenticate build")
        return
    entry = record_input(graph, cache)
    if entry is None:
        return
    graph.input_file(receipt)
    try:
        identity = validate_reproduction_receipt(graph, cache, entry, json.loads(receipt.read_text()))
    except (OSError, ValueError, KeyError, TypeError, AttributeError, sqlite3.Error) as error:
        graph.issue("unverified_cache_build", f"{relative}: {error}")
        return
    entry.update(
        identity_status="verified_reproduced_cache",
        source_product=identity["product"],
        actual_build=identity["build"],
        cache_receipt=str(receipt.relative_to(graph.data)),
    )
    _, tables, code = PLAYER_CACHES[relative]
    graph.resolve(
        code, None, "verified_exact_rebuild",
        f"{relative}: byte-identical rebuild from {len(tables)} authenticated {identity['build']} tables",
    )
