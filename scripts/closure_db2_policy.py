"""Readable-section proof for pinned DB2s with demonstrably unavailable keys."""

import csv
import hashlib
import io
from pathlib import Path
import re
import struct

from closure_nonmodel_receipts import is_hex, record_input
from server_db2 import db2_casc

POLICY = "DB2_ENCRYPTED_SECTION_KEY_UNAVAILABLE"


def read_proof_input(graph, relative, expected_sha256):
    relative = Path(relative)
    if relative.is_absolute() or ".." in relative.parts:
        raise ValueError(f"proof input must remain in data: {relative}")
    path = graph.data / relative
    entry = record_input(graph, path)
    if entry is None or entry["sha256"] != expected_sha256:
        raise ValueError(f"proof input hash differs: {relative}")
    return path.read_bytes()


def read_census_input(graph, descriptor):
    return read_proof_input(graph, descriptor["path"], descriptor["sha256"])


def parse_external_key_ids(raw):
    keys = set()
    for line in raw.decode().splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        fields = line.split()
        if len(fields) != 2 or not is_hex(fields[0], 16) or not is_hex(fields[1], 32):
            raise ValueError("invalid external TACT key row")
        keys.add(fields[0].upper())
    return keys


def parse_keyring_ids(raw):
    keys = set()
    for line in raw.decode().splitlines():
        if not line.startswith("key-"):
            continue
        name, value = line.split(" = ", 1)
        if not is_hex(name[4:], 16) or not is_hex(value, 32):
            raise ValueError("invalid keyring TACT key row")
        keys.add(bytes.fromhex(name[4:])[::-1].hex().upper())
    return keys


def read_key_census(graph, census, source):
    info = read_census_input(graph, census["build_info"])
    external = read_census_input(graph, census["external"])
    rows = [
        {key.split("!")[0]: value for key, value in row.items()}
        for row in csv.DictReader(io.StringIO(info.decode()), delimiter="|")
    ]
    active = [
        row
        for row in rows
        if row["Product"] == source["product"] and row["Active"] == "1"
    ]
    if len(active) != 1:
        raise ValueError("key census has no unique active source product")
    row = active[0]
    if any(
        row[field] != census[key]
        for field, key in [
            ("Product", "product"),
            ("Version", "build"),
            ("Build Key", "build_key"),
        ]
    ):
        raise ValueError("key census identity differs from its build-info snapshot")
    if row["Version"].split(".")[:-1] != source["build"].split(".")[:-1] or int(
        row["Version"].split(".")[-1]
    ) < int(source["build"].split(".")[-1]):
        raise ValueError("key census must be the same or later source build")
    keys = parse_external_key_ids(external)
    if row["KeyRing"] == "":
        if "keyring" in census:
            raise ValueError("key census supplies an undeclared keyring")
        return keys
    if "keyring" not in census:
        raise ValueError("key census omits the declared keyring")
    ring = read_census_input(graph, census["keyring"])
    if hashlib.md5(ring).hexdigest() != row["KeyRing"]:
        raise ValueError("keyring bytes differ from build-info content key")
    return keys | parse_keyring_ids(ring)


def prove_missing_key(table, section, available_keys):
    key = section["key_id"]
    if key in available_keys:
        raise ValueError(
            f"section {section['index']} key {key} is available; decrypting re-export required"
        )
    warnings = "\n".join(table.get("extraction_warnings", []))
    chunks = sorted(
        (int(offset), int(size))
        for size, offset in re.findall(
            r"(?<![0-9A-F])" + key + r" \(chunk \d+, (\d+) bytes at offset (\d+)\)",
            warnings,
        )
    )
    cursor = section["start"]
    for offset, size in chunks:
        if offset < cursor:
            continue
        if offset > cursor:
            break
        cursor += size
        if cursor >= section["end"]:
            return
    raise ValueError(
        f"section {section['index']} key {key} has no matching encrypted-chunk evidence"
    )


def invalid_utf8_claims(table):
    by_section = {}
    seen_ids = set()
    for claim in table.get("invalid_utf8_rows", []):
        record_id = claim["record_id"]
        if (
            claim["raw_sha256"] != table["db2_sha256"]
            or claim["reason"] != "invalid UTF-8 in source"
            or not claim["field"]
            or record_id in seen_ids
        ):
            raise ValueError(f"row {record_id}: invalid UTF-8 claim lacks unique source identity")
        seen_ids.add(record_id)
        by_section.setdefault(claim["section"], []).append(claim)
    return by_section


def validate_invalid_utf8(raw, claim, bounds):
    record_id = claim["record_id"]
    if bounds is not None:
        start, size = bounds
        field_start, field_end = claim["field_start"], claim["field_end"]
        if start <= field_start < field_end < start + size and raw[field_end] == 0:
            field = raw[field_start:field_end]
            if b"\0" not in field:
                try:
                    field.decode("utf-8")
                except UnicodeDecodeError as error:
                    if (
                        field_start + error.start == claim["offset"]
                        and field[error.start:error.end].hex() == claim["bytes_hex"]
                    ):
                        return
    raise ValueError(f"row {record_id}: invalid UTF-8 claim differs from readable source bytes")


def read_excluded_sections(raw, table, available_keys):
    # WDC5 metadata offsets/Q8I section layout match game-server db2_casc.read_header.
    # This inspects encryption boundaries only; the existing decoder owns row export.
    if raw[:4] != b"WDC5" or len(raw) < 204:
        raise ValueError("expected a complete pinned WDC5 header")
    record_size = struct.unpack_from("<I", raw, 144)[0]
    layout = struct.unpack_from("<I", raw, 156)[0]
    flags = struct.unpack_from("<H", raw, 172)[0]
    section_count = struct.unpack_from("<I", raw, 200)[0]
    if f"{layout:08X}" != table["layout"]:
        raise ValueError("pinned DB2 layout differs from its export receipt")
    if flags not in {0, 4, 5, 7}:
        raise ValueError(f"unsupported DB2 section flags {flags:#x}")
    excluded = []
    invalid_rows = invalid_utf8_claims(table)
    invalid_count = sum(map(len, invalid_rows.values()))
    warnings = "\n".join(table.get("extraction_warnings", []))
    for index in range(section_count):
        section_header = struct.unpack_from("<Q8I", raw, 204 + index * 40)
        key, start, count, strings, _, ids, relations, _, copies = section_header
        sparse = flags in {5, 7}
        if sparse:
            # Trailing sparse IDs can be outside the missing-key BLTE chunk.
            _, map_at, proof_end = db2_casc.validate_sparse_section(raw, section_header)
        else:
            db2_casc.validate_fixed_section(raw, section_header, record_size)
            proof_end = start + count * record_size + strings + ids + 8 * copies + relations
        if not db2_casc.key_is_unavailable(key, available_keys):
            key_id = f"{key:016X}"
            if key and re.search(key_id + r" \(chunk \d+, \d+ bytes at offset " + str(start) + r"\)", warnings):
                raise ValueError(f"section {index} key {key_id} is available; decrypting re-export required")
            if sparse:
                ids, entries = db2_casc.read_sparse_offset_map(raw, section_header, flags, map_at, proof_end)
                claims = invalid_rows.pop(index, [])
                if claims:
                    bounds_by_id = dict(zip(ids, entries))
                    for claim in claims:
                        validate_invalid_utf8(raw, claim, bounds_by_id.get(claim["record_id"]))
            continue
        if not count:
            continue
        key_id = f"{key:016X}"
        section = {
            "index": index,
            "key_id": key_id,
            "records": count,
            "copy_records": copies,
            "start": start,
            "end": proof_end,
        }
        prove_missing_key(table, section, available_keys)
        excluded.append(
            {
                name: section[name]
                for name in ["index", "key_id", "records", "copy_records"]
            }
        )
    if invalid_rows:
        raise ValueError("invalid UTF-8 claims lack readable sparse section evidence")
    count = sum(section["records"] for section in excluded)
    if not excluded or count + invalid_count != table["unreadable_records"]:
        raise ValueError(
            "not every unreadable export row has a documented source exclusion"
        )
    return excluded


def verify_readable_sections(graph, path, table, source):
    policy = table["readable_section_policy"]
    if policy["name"] != POLICY:
        raise ValueError(f"unknown policy {policy['name']}")
    raw = read_proof_input(graph, policy["raw_path"], table["db2_sha256"])
    available = read_key_census(graph, policy["key_census"], source)
    sections = read_excluded_sections(raw, table, available)
    return {
        "path": str(path.relative_to(graph.data)),
        "policy": POLICY,
        "source_product": source["product"],
        "source_build": source["build"],
        "key_census_build": policy["key_census"]["build"],
        "key_availability_premise": "monotonic pushed-key availability; disclosed later census, not source-build substitution",
        "excluded_records": sum(section["records"] for section in sections),
        "excluded_copy_records": sum(section["copy_records"] for section in sections),
        "excluded_rows": sum(
            section["records"] + section["copy_records"] for section in sections
        ) + len(table.get("invalid_utf8_rows", [])),
        "invalid_utf8_rows": table.get("invalid_utf8_rows", []),
        "sections": sections,
    }
