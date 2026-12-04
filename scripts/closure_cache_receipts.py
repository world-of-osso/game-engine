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


def cache_source_keys(cache, version):
    with closing(sqlite3.connect(cache.resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
        if db.execute("PRAGMA user_version").fetchone() != (version,):
            raise ValueError(f"expected cache SQLite user_version {version}")
        return [row[0] for row in db.execute("SELECT source FROM source_files ORDER BY source")]


def authenticated_cache_sources(graph, cache):
    relative = str(cache.relative_to(graph.data))
    version, tables, _ = PLAYER_CACHES[relative]
    sources = {}
    keys = []
    for name in tables:
        relative = f'db2/active/{name}.csv'
        if not graph.verify_metadata(graph.data / relative, name, product='wow'):
            raise ValueError(f'complete authenticated cache source unavailable: {relative}')
        entry = graph.inputs[relative]
        if entry['identity_status'] != 'verified_export':
            raise ValueError(f'complete authenticated cache source unavailable: {relative}')
        receipt = entry['export_receipt']
        identity = json.loads((graph.data / receipt).read_text())['identity']
        sha = entry['sha256']
        keys.append(f"db2/{identity['product']}/{identity['build']}/{identity['build_key']}/{sha}/{name}.csv")
        sources[relative] = {
            'sha256': sha, 'build': identity['build'], 'build_key': identity['build_key'],
            'product': identity['product'], 'receipt': receipt,
        }
    if cache_source_keys(cache, version) != sorted(keys):
        raise ValueError('cache source receipt identities differ from the Retail importer')
    return sources


def validate_reproduction_receipt(graph, cache, entry, document):
    relative = str(cache.relative_to(graph.data))
    if document["version"] != 2 or document["cache_path"] != relative:
        raise ValueError("invalid player appearance cache receipt identity")
    if (
        document["cache_sha256"] != entry["sha256"]
        or document["rebuilt_cache_sha256"] != entry["sha256"]
        or not is_hex(document["importer_sha256"], 64)
    ):
        raise ValueError("cache bytes differ from the recorded exact rebuild")
    sources = authenticated_cache_sources(graph, cache)
    if document['sources'] != sources:
        raise ValueError('rebuild receipt source identity or hashes differ')
    return sorted({source['build'] for source in sources.values()})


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
        builds = validate_reproduction_receipt(graph, cache, entry, json.loads(receipt.read_text()))
    except (OSError, ValueError, KeyError, TypeError, AttributeError, sqlite3.Error) as error:
        graph.issue("unverified_cache_build", f"{relative}: {error}")
        return
    entry.update(
        identity_status="verified_reproduced_cache",
        source_product='wow',
        actual_build=builds[0] if len(builds) == 1 else None,
        actual_builds=builds,
        cache_receipt=str(receipt.relative_to(graph.data)),
    )
    _, tables, code = PLAYER_CACHES[relative]
    graph.resolve(
        code, None, "verified_exact_rebuild",
        f"{relative}: byte-identical rebuild from {len(tables)} authenticated tables ({', '.join(builds)})",
    )
