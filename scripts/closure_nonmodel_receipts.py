"""Qualify selected native flat bytes and exported DB2s from existing receipts.

Generic byte receipts are provenance/closure-extract.jsonl, not ModelAssetIndex.
Exported tables use the receipt selected for their exact runtime path. Never
extract, try another product after a failed route, or promote hash-only UI
inventories into source identity.
"""

from collections import Counter, defaultdict
import csv
import hashlib
import io
import json
from pathlib import Path
import struct

from asset_closure import RUNTIME_STARS_FDID
from db2_source import RETAIL_ROOT_ALIASES


SOUND_KINDS = {"ogg", "mp3", "wav", "audio"}
MATERIAL_TABLE = "db2/forever/ChrCustomizationMaterial.csv"
MATERIAL_RECEIPT = "provenance/db2-row-receipts/ChrCustomizationMaterial.json"
MATERIAL_RAW = "provenance/db2-row-receipts/3459652.db2"
MATERIAL_IDENTITY = {
    "product": "wow_classic_beta", "build": "1.60.1.70450",
    "build_key": "84bea4233331e390fda8724c6f91ffa5",
}
MATERIAL_FIELDS = ("ID", "ChrModelTextureTargetID", "MaterialResourcesID")
TEXTURE_TABLE = "db2/forever/TextureFileData.csv"
TEXTURE_RECEIPT = "provenance/db2-row-receipts/TextureFileData.json"
TEXTURE_RAW = "provenance/db2-row-receipts/982459.db2"
TEXTURE_FIELDS = ("FileDataID", "UsageType", "MaterialResourcesID")
EXTRA_TABLE = "db2/forever/CreatureDisplayInfoExtra.csv"
OPTION_TABLE = "db2/forever/CreatureDisplayInfoOption.csv"
OPTION_FIELDS = ("ID", "ChrCustomizationOptionID", "ChrCustomizationChoiceID", "CreatureDisplayInfoExtraID")
MODEL_MATERIAL_TABLE = "db2/forever/ItemDisplayInfoModelMatRes.csv"
ITEM_MATERIAL_TABLE = "db2/forever/ItemDisplayInfoMaterialRes.csv"
MODEL_TABLE = "db2/forever/ModelFileData.csv"
EXTRA_FIELDS = ("ID", "DisplayRaceID", "DisplaySexID", "DisplayClassID", "Flags",
                "BakeMaterialResourcesID", "HDBakeMaterialResourcesID")
MODEL_MATERIAL_FIELDS = ("ID", "MaterialResourcesID", "TextureType", "ModelIndex", "ItemDisplayInfoID")
ITEM_MATERIAL_FIELDS = ("ID", "ComponentSection", "MaterialResourcesID", "ItemDisplayInfoID")
MODEL_FIELDS = ("FileDataID", *(f"GeoBox_{i}" for i in range(6)), "Flags", "LodCount", "ModelResourcesID")


def row_receipt_paths(name, fdid, fields, extension):
    directory = "provenance/db2-row-receipts"
    return f"{directory}/{name}.json", f"{directory}/{fdid}.{extension}", fdid, fields


ROW_RECEIPTS = {
    MATERIAL_TABLE: (MATERIAL_RECEIPT, MATERIAL_RAW, 3459652, MATERIAL_FIELDS),
    TEXTURE_TABLE: (TEXTURE_RECEIPT, TEXTURE_RAW, 982459, TEXTURE_FIELDS),
    EXTRA_TABLE: row_receipt_paths("CreatureDisplayInfoExtra", 1264997, EXTRA_FIELDS, "blte"),
    OPTION_TABLE: row_receipt_paths("CreatureDisplayInfoOption", 3692043, OPTION_FIELDS, "blte"),
    MODEL_MATERIAL_TABLE: row_receipt_paths("ItemDisplayInfoModelMatRes", 4050937, MODEL_MATERIAL_FIELDS, "blte"),
    ITEM_MATERIAL_TABLE: row_receipt_paths("ItemDisplayInfoMaterialRes", 1280614, ITEM_MATERIAL_FIELDS, "blte"),
    MODEL_TABLE: row_receipt_paths("ModelFileData", 1337833, MODEL_FIELDS, "db2"),
}
# These audit metadata sources have no runtime CSV. The retained source
# receipt defines the selected projection, not a new runtime table export.
ROW_SOURCE_ONLY = {EXTRA_TABLE, OPTION_TABLE, MODEL_MATERIAL_TABLE}
CLEAR_SECTION_TABLES = ROW_SOURCE_ONLY | {ITEM_MATERIAL_TABLE}
RESOURCE_TABLES = {TEXTURE_TABLE, MODEL_TABLE}


def selected_tuple_hash(fields, rows):
    stream = io.StringIO(newline="")
    writer = csv.writer(stream)
    writer.writerow(fields)
    writer.writerows(rows)
    return hashlib.sha256(stream.getvalue().encode()).hexdigest()


def material_tuple_hash(rows):
    return selected_tuple_hash(MATERIAL_FIELDS, rows)


def decode_selected_source(raw, relative, document):
    from export_db2_csv import TABLES, read_wdc5

    layout = {
        TEXTURE_TABLE: 0xBD7C74C2,
        EXTRA_TABLE: 0x4D9FE25C,
        OPTION_TABLE: 0x2F331C33,
        MODEL_MATERIAL_TABLE: TABLES["ItemDisplayInfoModelMatRes"][0],
        ITEM_MATERIAL_TABLE: TABLES["ItemDisplayInfoMaterialRes"][0],
        MODEL_TABLE: TABLES["ModelFileData"][0],
        MATERIAL_TABLE: TABLES["ChrCustomizationMaterial"][0],
    }[relative]
    if document["layout"] != f"{layout:08X}":
        raise ValueError("selected row layout mismatch")
    records, dropped, _, _ = read_wdc5(raw, layout, id_field=int(relative == MODEL_TABLE), available_keys=set())
    if dropped and relative not in CLEAR_SECTION_TABLES:
        raise ValueError("selected row raw DB2 has unreadable rows")
    if relative in CLEAR_SECTION_TABLES and dropped != document["unreadable_records"]:
        raise ValueError("clear-section unreadable row count differs")
    return {identity: decoded_tuple(relative, identity, values, parent)
            for identity, (values, parent, _) in records.items()}


def decoded_tuple(relative, identity, values, parent):
    if relative == MATERIAL_TABLE:
        return (identity, *values)
    if relative in {OPTION_TABLE, MODEL_MATERIAL_TABLE, ITEM_MATERIAL_TABLE}:
        if parent is None:
            raise ValueError(f"selected row {identity}: missing parent relationship")
        return (identity, *values, parent)
    if relative == EXTRA_TABLE:
        if len(values) != 7 or values[0] != identity:
            raise ValueError(f"CreatureDisplayInfoExtra {identity}: inline ID mismatch")
        return tuple(values)
    if relative == MODEL_TABLE:
        if len(values) != 5 or values[1] != identity or values[4] != (parent or 0):
            raise ValueError(f"ModelFileData {identity}: inline ID or relationship mismatch")
        # The six floats occupy a single 192-bit field. Compare their binary32
        # representations, including sign bits, rather than formatted decimals.
        box = struct.unpack("<6I", values[0].to_bytes(24, "little"))
        return (identity, *box, *values[2:])
    if len(values) != 3 or values[0] != identity or values[2] != parent:
        raise ValueError(f"TextureFileData {identity}: inline ID or relationship mismatch")
    return tuple(values)


def resource_counts(rows):
    return Counter(row[-1] for row in rows)


def verify_selected_resources(relative, selected, source):
    selected_counts = resource_counts(selected)
    source_counts = resource_counts(source)
    for resource, count in selected_counts.items():
        if relative == MODEL_TABLE and count != 1:
            raise ValueError(f"model resource {resource} is not a singleton")
        if count != source_counts[resource]:
            raise ValueError(f"resource {resource} receipt does not cover every source row")


def authenticated_selected_tuples(graph, relative, document):
    _, raw_relative, fdid, fields = ROW_RECEIPTS[relative]
    if document["identity"] != MATERIAL_IDENTITY or document["fdid"] != fdid:
        raise ValueError("wrong selected row source identity")
    if not is_hex(document["encoding_key"], 32):
        raise ValueError("invalid selected row encoding key")
    raw = read_selected_source(graph, relative, raw_relative, document)
    source = decode_selected_source(raw, relative, document)
    selected = document["rows"]
    tuples = {row[0]: tuple(row) for row in selected}
    if (not tuples or len(tuples) != len(selected) or selected != sorted(selected)
            or selected_tuple_hash(fields, selected) != document["rows_sha256"]):
        raise ValueError("invalid selected tuple inventory")
    for identity, row in tuples.items():
        if source.get(identity) != row:
            raise ValueError(f"receipt tuple {identity} differs from raw DB2")
    if relative in RESOURCE_TABLES:
        verify_selected_resources(relative, tuples.values(), source.values())
    return tuples


def read_selected_source(graph, relative, raw_relative, document):
    from closure_row_sources import clear_section_db2

    path = graph.data / raw_relative
    entry = record_input(graph, path)
    raw = path.read_bytes()
    if entry is None or hashlib.sha256(raw).hexdigest() != entry["sha256"]:
        raise ValueError("selected row source changed during audit")
    if relative in CLEAR_SECTION_TABLES:
        if document.get("source_mode") != "clear_sections" or not is_hex(document.get("content_key"), 32):
            raise ValueError("missing clear-section source identity")
        return clear_section_db2(raw, document)
    if (entry["sha256"] != document["raw_sha256"]
            or hashlib.md5(raw).hexdigest() != document["content_key"]):
        raise ValueError("selected row raw DB2 identity mismatch")
    return raw


def runtime_value(field, value):
    if field.startswith("GeoBox_"):
        return struct.unpack("<I", struct.pack("<f", float(value)))[0]
    return int(value)


def matching_runtime_rows(raw_csv, fields, selected, *, require_complete_resources):
    rows = csv.DictReader(io.StringIO(raw_csv.decode("utf-8-sig"), newline=""))
    by_id = defaultdict(list)
    for row in rows:
        values = tuple(runtime_value(key, row[key]) for key in fields)
        by_id[values[0]].append((values, row))
    matched = {}
    for identity, expected in selected.items():
        candidates = by_id[identity]
        if len(candidates) == 1 and candidates[0][0] == expected:
            matched[identity] = candidates[0][1]
    if not require_complete_resources:
        return list(matched.values())
    runtime_counts = resource_counts(values for candidates in by_id.values() for values, _ in candidates)
    matched_counts = resource_counts(selected[identity] for identity in matched)
    complete = {resource for resource, count in resource_counts(selected.values()).items()
                if count == runtime_counts[resource] == matched_counts[resource]}
    return [row for identity, row in matched.items() if selected[identity][-1] in complete]


def qualified_selected_rows(graph, path, product):
    """Expose only selected, source-authenticated tuples equal to the runtime CSV."""
    relative = str(path.relative_to(graph.data))
    source_only = relative in ROW_SOURCE_ONLY and not path.is_file()
    if not source_only:
        entry = record_input(graph, path)
        if entry is None:
            return []
        entry.update(identity_status="unverified", source_product=None, actual_build=None)
    try:
        receipt_relative, _, _, fields = ROW_RECEIPTS[relative]
        if product != MATERIAL_IDENTITY["product"]:
            raise ValueError("wrong selected row runtime product")
        receipt = graph.data / receipt_relative
        if source_only and not receipt.is_file():
            graph.issue("missing_metadata_file", relative)
            return []
        receipt_entry = record_input(graph, receipt)
        if receipt_entry is None:
            return []
        document = json.loads(receipt.read_text())
        selected = authenticated_selected_tuples(graph, relative, document)
        if source_only:
            entry = receipt_entry
            entry.update(source_product=None, actual_build=None, selected_projection=relative)
            admitted = [dict(zip(fields, map(str, row))) for row in selected.values()]
        else:
            # Compare selected tuples against runtime bytes, not a legacy receipt.
            raw_csv = path.read_bytes()
            if hashlib.sha256(raw_csv).hexdigest() != entry["sha256"]:
                raise ValueError("selected row runtime CSV changed during audit")
            admitted = matching_runtime_rows(raw_csv, fields, selected,
                                             require_complete_resources=relative in RESOURCE_TABLES)
    except (OSError, ValueError, KeyError, TypeError, IndexError, OverflowError, struct.error) as error:
        graph.issue("missing_metadata_receipt", f"{relative}: row receipt: {error}")
        return []
    entry.update(
        identity_status="authenticated_selected_rows",
        row_source_product=MATERIAL_IDENTITY["product"],
        row_actual_build=MATERIAL_IDENTITY["build"],
        row_receipt=receipt_relative,
        row_source_mode="clear_sections" if relative in CLEAR_SECTION_TABLES else "full_decoded",
        admitted_rows=len(admitted),
    )
    if relative in CLEAR_SECTION_TABLES:
        entry["unreadable_source_records"] = document["unreadable_records"]
    return admitted


def is_hex(value, size):
    return (
        isinstance(value, str)
        and len(value) == size
        and all(character in "0123456789abcdefABCDEF" for character in value)
    )


def family(kind):
    if kind in SOUND_KINDS:
        return "sound"
    if kind in {"adt", "wmo", "wdt", "wdl", "ttf", "m2", "skin"}:
        return kind
    return "texture" if kind in {"blp", "blob"} else None


def record_input(graph, path):
    relative = str(path.relative_to(graph.data))
    with path.open("rb") as stream:
        sha256 = hashlib.file_digest(stream, "sha256").hexdigest()
    entry = graph.inputs.get(relative)
    if entry is not None and entry["sha256"] != sha256:
        entry.update(
            identity_status="unverified",
            source_product=None,
            actual_build=None,
            changed_sha256=sha256,
        )
        graph.issue(
            "receipt_input_changed",
            f"{relative}: input changed inside the audit cohort",
        )
        return None
    return graph.inputs.setdefault(
        relative, {"path": relative, "size": path.stat().st_size, "sha256": sha256}
    )


def table_receipt_route(graph, relative, requested):
    if relative.startswith("db2/forever/"):
        directory, key = "db2/forever", relative.removeprefix("db2/forever/")
        section = "tables"
        allowed = {"wow_classic_beta", "wowf"}
        if requested != "wow_classic_beta":
            raise ValueError(f"wrong Forever catalog product {requested}")
    elif relative.startswith("db2/active/"):
        if requested != 'wow':
            raise ValueError(f'wrong Retail catalog product {requested}')
        directory, key = "db2/active", relative.removeprefix("db2/active/")
        section, allowed = "tables", {"wow"}
    elif Path(relative).parent == Path('.') and Path(relative).suffix == '.csv':
        if requested != 'wow':
            raise ValueError(f'wrong Retail alias product {requested}')
        directory, key = "db2/active", relative
        section, allowed = "aliases", {"wow"}
    else:
        return None
    index = graph.data / directory / "receipt-routes.json"
    routes = json.loads(index.read_text()).get(section, {})
    graph.input_file(index)
    if key not in routes:
        raise ValueError(f"{index.relative_to(graph.data)} has no route for {key}")
    route = routes[key]
    path = Path(route["receipt"])
    if path.is_absolute() or ".." in path.parts or path.name != "receipt.json" or route["product"] not in allowed:
        raise ValueError(f"invalid route for {key} in {index.relative_to(graph.data)}")
    return graph.data / path, route["product"]


def qualify_legacy_forever(graph, relative, entry, table, identity, receipt_path):
    from closure_db2_policy import read_proof_input
    from forever_70205_policy import frozen_section_keys

    if (identity["product"], identity["build"], identity["build_key"]) != (
        "wow_classic_beta", "1.60.1.70205", "842b2e5d11f8d6fe257a5b73bd5cf6c6"
    ):
        raise ValueError("historical DB2 receipt has the wrong product or build")
    raw_path = table["historical_raw"]
    raw_sha = table["db2_sha256"]
    if Path(raw_path).name != f"{table['fdid']}.db2":
        raise ValueError("historical raw path does not match the table FDID")
    read_proof_input(graph, raw_path, raw_sha)
    frozen_section_keys(Path(raw_path), raw_sha)
    entry.update(
        source_product=identity["product"],
        actual_build=identity["build"],
        identity_status="verified_historical_export",
        unreadable_records=table.get("unreadable_records", 0),
        export_receipt=str(receipt_path.relative_to(graph.data)),
    )
    return True


def verify_table(graph, path, name, *, product=None, receipt_path=None):
    relative = str(path.relative_to(graph.data))
    graph.db2_policy_exclusions.pop(relative, None)
    entry = record_input(graph, path)
    if entry is None:
        return False
    if relative in ROW_RECEIPTS:
        entry.setdefault("identity_status", "unverified")
        entry.setdefault("source_product", None)
        entry.setdefault("actual_build", None)
        graph.issue("missing_metadata_receipt", f"{relative}: only selected-row admission is supported")
        return False
    entry.update(identity_status="unverified", source_product=None, actual_build=None)
    requested = product if product is not None else graph.product
    try:
        route = table_receipt_route(graph, relative, requested)
    except (OSError, ValueError, KeyError, AttributeError, TypeError) as error:
        graph.issue("missing_metadata_receipt", f"{relative}: {error}")
        return False
    if route is not None:
        receipt_path, requested = route
    elif receipt_path is None:
        receipt_path = path.parent / "receipt.json"
    if not receipt_path.is_file():
        graph.issue(
            "missing_metadata_receipt",
            f"{path.relative_to(graph.data)}: expected {receipt_path.relative_to(graph.data)}",
        )
        return False
    if record_input(graph, receipt_path) is None:
        return False
    document = json.loads(receipt_path.read_text())
    identity = document.get("identity", {})
    if identity.get("product") != requested:
        graph.issue(
            "metadata_product_mismatch",
            f"{path.relative_to(graph.data)}: requested {requested}, receipt {identity.get('product')!r}",
        )
        return False
    if (
        not is_hex(identity.get("build_key"), 32)
        or not isinstance(identity.get("build"), str)
        or not identity["build"]
    ):
        graph.issue(
            "metadata_receipt_mismatch",
            f"{path.relative_to(graph.data)}: invalid export build identity",
        )
        return False
    table = document.get("tables", {}).get(name)
    if not table or not identity.get("build") or not identity.get("build_key"):
        graph.issue(
            "missing_metadata_receipt",
            f"{path.relative_to(graph.data)}: no authenticated {name} table export receipt",
        )
        return False
    if entry["sha256"] != table.get("csv_sha256"):
        graph.issue(
            "metadata_receipt_mismatch",
            f"{path.relative_to(graph.data)}: CSV SHA256 differs from export receipt",
        )
        return False
    unreadable = table.get("unreadable_records", 0)
    if not isinstance(unreadable, int) or unreadable < 0:
        graph.issue(
            "metadata_receipt_mismatch",
            f"{path.relative_to(graph.data)}: invalid unreadable-record count",
        )
        return False
    if table.get("content_authenticated") is not True:
        if relative.startswith("db2/forever/") and "historical_raw" in table:
            try:
                return qualify_legacy_forever(graph, relative, entry, table, identity, receipt_path)
            except (OSError, ValueError, KeyError) as error:
                graph.issue("db2_policy_refused", f"{relative}: historical export: {error}")
                return False
        if not table.get("readable_section_policy"):
            graph.issue(
                "missing_metadata_receipt",
                f"{relative}: no authenticated {name} table export receipt",
            )
            return False
        from closure_db2_policy import POLICY, verify_readable_sections

        try:
            proof = verify_readable_sections(graph, path, table, identity)
        except (ValueError, KeyError, OSError, struct.error) as error:
            graph.issue("db2_policy_refused", f"{relative}: {POLICY}: {error}")
            return False
        graph.db2_policy_exclusions[relative] = proof
        entry.update(
            source_product=identity["product"],
            actual_build=identity["build"],
            identity_status="authenticated_readable_sections",
            excluded_records=proof["excluded_records"],
            excluded_copy_records=proof["excluded_copy_records"],
            excluded_rows=proof["excluded_rows"],
            db2_policy=POLICY,
            export_receipt=str(receipt_path.relative_to(graph.data)),
        )
        return True
    entry.update(
        source_product=identity["product"],
        actual_build=identity["build"],
        identity_status="authenticated_partial_export"
        if unreadable
        else "verified_export",
        unreadable_records=unreadable,
        export_receipt=str(receipt_path.relative_to(graph.data)),
    )
    if unreadable:
        graph.issue(
            "metadata_unreadable_records",
            f"{path.relative_to(graph.data)}: {unreadable} records unavailable in authenticated export",
        )
    return True


def native_flat_asset(row):
    if row["receipt_selected"] or not family(row["type"]):
        return False
    # LightingCatalog still reads the shared Retail stars model and its primary
    # SFID from flat paths. This does not admit ordinary model-chain receipts.
    if row["type"] == "m2":
        return row["requested_product"] == "wow" and row["fdid"] == RUNTIME_STARS_FDID
    if row["type"] == "skin":
        return row["requested_product"] == "wow" and any(
            parent == RUNTIME_STARS_FDID and product == "wow" and reason == "SFID[0]"
            for product, _, parent, reason in row["source_edges"]
        )
    return True


def file_md5(data, relative, cache):
    if relative not in cache:
        with (data / relative).open("rb") as stream:
            cache[relative] = hashlib.file_digest(stream, "md5").hexdigest()
    return cache[relative]


def matches_payload(graph, asset, row, md5):
    actual = next(
        (item for item in asset["present_files"] if item["path"] == row["path"]), None
    )
    if actual is None or len({item["sha256"] for item in asset["present_files"]}) != 1:
        return False
    valid = actual["size"] == row.get("size") and actual["sha256"] == row.get("sha256")
    if row["path"] in graph.native_spell_decodes:
        decode = graph.native_spell_decodes[row["path"]]
        valid = valid and decode is not None and decode[1] == actual["sha256"]
    return valid and file_md5(graph.data, row["path"], md5) == row.get("content_key")


def requested_receipts(ledger, wanted):
    with ledger.open() as stream:
        for line_number, line in enumerate(stream, 1):
            try:
                row = json.loads(line)
            except json.JSONDecodeError as error:
                raise ValueError(
                    f"{ledger}:{line_number}: invalid extraction receipt"
                ) from error
            key = (
                row.get("product"),
                row.get("fdid"),
                family(row.get("type")),
                row.get("path"),
            )
            for index in wanted.get(key, []):
                yield row, index


def valid_file_identity(row):
    return (
        isinstance(row.get("actual_build"), str)
        and bool(row["actual_build"])
        and is_hex(row.get("build_config"), 32)
        and is_hex(row.get("content_key"), 32)
        and row.get("disposition") in {"extracted", "verified_existing"}
    )


def qualify_flat_assets(graph, asset_rows):
    assets = [row for row in asset_rows if native_flat_asset(row)]
    if not assets:
        return
    wanted = defaultdict(list)
    matched = [False] * len(assets)
    verified = [set() for _ in assets]
    for index, asset in enumerate(assets):
        for relative in asset["locations"]:
            wanted[
                (
                    asset["requested_product"],
                    asset["fdid"],
                    family(asset["type"]),
                    relative,
                )
            ].append(index)
    ledger = graph.data / "provenance/closure-extract.jsonl"
    md5 = {}
    if ledger.is_file() and record_input(graph, ledger) is not None:
        for row, index in requested_receipts(ledger, wanted):
            matched[index] = True
            if valid_file_identity(row) and matches_payload(
                graph, assets[index], row, md5
            ):
                verified[index].add((row["actual_build"], row["build_config"]))
    for index, asset in enumerate(assets):
        proofs = sorted(verified[index])
        if proofs:
            builds = sorted({build for build, _ in proofs})
            asset.update(
                identity_status="verified_receipt",
                source_product=asset["requested_product"],
                actual_build=builds[0] if len(builds) == 1 else None,
                verified_builds=builds,
                file_receipt_build_keys=sorted({key for _, key in proofs}),
                receipt_family="closure-extract",
            )
        else:
            code = "file_receipt_mismatch" if matched[index] else "missing_file_receipt"
            graph.issue(
                code,
                f"{asset['requested_product']} {asset['fdid']}.{asset['type']}: actual flat paths {sorted(asset['locations'])}; no matching size/SHA256/content-key source receipt",
                asset["fdid"],
            )
