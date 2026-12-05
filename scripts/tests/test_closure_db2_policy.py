"""Pinned partial DB2s: named unavailable-key policy, never whole-file promotion."""

import copy
import hashlib
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from closure_db2_policy import read_excluded_sections
from closure_receipts import ReceiptClosure
from closure_seeds import Catalogs

POLICY = "DB2_ENCRYPTED_SECTION_KEY_UNAVAILABLE"
MISSING_KEY = "583C5B29BF208655"
SECOND_KEY = "46BCA0B39E7864FF"


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def partial_db2(excluded, copies=0):
    start = 204 + 40 * (1 + len(excluded))
    raw = bytearray(start + 4 * (1 + sum(count for _, count in excluded)) + 8 * copies)
    raw[:4] = b"WDC5"
    struct.pack_into(
        "<9I",
        raw,
        136,
        1 + sum(n for _, n in excluded),
        1,
        4,
        0,
        0,
        0x12345678,
        42,
        90,
        2,
    )
    struct.pack_into("<HH", raw, 172, 4, 0)
    struct.pack_into("<7I", raw, 176, 1, 0, 0, 0, 0, 0, 1 + len(excluded))
    struct.pack_into("<Q8I", raw, 204, 0, start, 1, 0, 0, 0, 0, 0, 0)
    struct.pack_into("<I", raw, start, 42)
    start += 4
    warnings = []
    for index, (key, count) in enumerate(excluded, 1):
        section_copies = copies if index == 1 else 0
        struct.pack_into(
            "<Q8I",
            raw,
            204 + index * 40,
            int(key, 16),
            start,
            count,
            0,
            0,
            0,
            0,
            0,
            section_copies,
        )
        size = 4 * count + 8 * section_copies
        warnings.append(
            f"CASC warning: FDID 1349477 has encrypted chunks with unknown TACT keys, zero-filled: {key} (chunk {index}, {size} bytes at offset {start})"
        )
        start += size
    return bytes(raw), warnings


def sparse_proof():
    raw = bytearray(284)
    raw[:4] = b"WDC5"
    struct.pack_into("<I", raw, 156, 0x12345678)
    struct.pack_into("<H", raw, 172, 5)
    struct.pack_into("<I", raw, 200, 2)
    for index, key in enumerate((SECOND_KEY, MISSING_KEY)):
        start = len(raw)
        struct.pack_into("<Q8I", raw, 204 + 40 * index,
                         int(key, 16), start, 1, 0, start + 4, 0, 0, 1, 0)
        raw.extend(struct.pack("<IIHI", 0, start, 4, 42 + index))
    table = {"layout": "12345678", "unreadable_records": 1,
             "extraction_warnings": [f"{MISSING_KEY} (chunk 1, 10 bytes at offset 298)"]}
    return raw, table


class SparseDb2PolicyTests(unittest.TestCase):
    def test_valid_sparse_offsets_and_missing_key_qualify(self):
        raw, table = sparse_proof()
        self.assertEqual(read_excluded_sections(raw, table, {SECOND_KEY}), [
            {"index": 1, "key_id": MISSING_KEY, "records": 1, "copy_records": 0},
        ])

    def test_only_contiguous_chunks_for_the_missing_key_cover_a_section(self):
        raw, table = sparse_proof()
        for second_offset, second_key, qualifies in (
            (302, MISSING_KEY, True),
            (303, MISSING_KEY, False),
            (302, SECOND_KEY, False),
        ):
            with self.subTest(offset=second_offset, key=second_key):
                table["extraction_warnings"] = [
                    f"{MISSING_KEY} (chunk 1, 4 bytes at offset 298)",
                    f"{second_key} (chunk 2, 6 bytes at offset {second_offset})",
                ]
                if qualifies:
                    self.assertEqual(read_excluded_sections(raw, table, {SECOND_KEY}), [
                        {"index": 1, "key_id": MISSING_KEY, "records": 1, "copy_records": 0},
                    ])
                else:
                    with self.assertRaisesRegex(ValueError, "no matching encrypted-chunk evidence"):
                        read_excluded_sections(raw, table, {SECOND_KEY})

    def test_unavailable_key_does_not_hide_bad_sparse_declarations(self):
        for offset, value, message in (
            (16, 1, "section shape"), (24, 1, "section shape"),
            (28, 1, "relationship map size"), (32, 0, "section shape"),
        ):
            with self.subTest(offset=offset):
                raw, table = sparse_proof()
                struct.pack_into("<I", raw, 244 + offset, value)
                with self.assertRaisesRegex(ValueError, message):
                    read_excluded_sections(raw, table, {SECOND_KEY})

    def test_only_observed_invalid_utf8_in_a_readable_row_is_an_exclusion(self):
        raw, table = sparse_proof()
        raw[284:288] = b"A\xa0\0\0"
        table["db2_sha256"] = digest(raw)
        table["unreadable_records"] = 2
        claim = {
            "record_id": 42,
            "section": 0,
            "field": "Description_lang",
            "field_start": 284,
            "field_end": 286,
            "offset": 285,
            "bytes_hex": "a0",
            "reason": "invalid UTF-8 in source",
            "raw_sha256": table["db2_sha256"],
        }
        table["invalid_utf8_rows"] = [claim]
        self.assertEqual(read_excluded_sections(raw, table, {SECOND_KEY}), [
            {"index": 1, "key_id": MISSING_KEY, "records": 1, "copy_records": 0},
        ])
        for change in ({"record_id": 99}, {"offset": 284}, {"bytes_hex": "80"},
                       {"section": 1}, {"raw_sha256": "0" * 64}):
            with self.subTest(change=change):
                table["invalid_utf8_rows"] = [{**claim, **change}]
                with self.assertRaisesRegex(ValueError, "invalid UTF-8 claim"):
                    read_excluded_sections(raw, table, {SECOND_KEY})

    def test_available_section_offset_entries_are_validated(self):
        raw, table = sparse_proof()
        struct.pack_into("<I", raw, 288, 298)
        with self.assertRaisesRegex(ValueError, "row 42: invalid offset/size"):
            read_excluded_sections(raw, table, {SECOND_KEY})


class EncryptedDb2PolicyTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.data = Path(self.temporary.name)
        self.raw_path = "provenance/db2/1349477.db2"
        self.csv = b"ID,Directory,WdtFileDataID\n42,ReadableMap,1000\n"
        self.prepare([(MISSING_KEY, 1)])

    def put(self, path, raw):
        destination = self.data / path
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(raw)
        return {"path": path, "sha256": digest(raw)}

    def prepare(self, excluded, copies=0):
        raw, warnings = partial_db2(excluded, copies)
        self.put(self.raw_path, raw)
        self.put("db2/fixture/Map.csv", self.csv)
        ring = b"# Keyring Configuration\nkey-1000000000000000 = 11111111111111111111111111111111\n"
        ring_key = hashlib.md5(ring).hexdigest()
        info = (
            "Active!DEC:1|Build Key!HEX:16|Version!STRING:0|KeyRing!HEX:16|Product!STRING:0\n"
            f"1|{'b' * 32}|12.1.5.70529|{ring_key}|wow\n"
        ).encode()
        census = {
            "product": "wow",
            "build": "12.1.5.70529",
            "build_key": "b" * 32,
            "build_info": self.put("provenance/keys/.build.info", info),
            "keyring": self.put("provenance/keys/keyring", ring),
            "external": self.put(
                "provenance/keys/WoW.txt",
                b"0000000000000020 22222222222222222222222222222222\n",
            ),
        }
        self.document = {
            "identity": {
                "product": "wow",
                "build": "12.1.5.70448",
                "build_key": "a" * 32,
            },
            "tables": {
                "Map": {
                    "fdid": 1349477,
                    "layout": "12345678",
                    "rows": 1,
                    "db2_sha256": digest(raw),
                    "csv_sha256": digest(self.csv),
                    "content_authenticated": False,
                    "unreadable_records": sum(count for _, count in excluded),
                    "extraction_warnings": warnings,
                    "readable_section_policy": {
                        "name": POLICY,
                        "raw_path": self.raw_path,
                        "key_census": census,
                    },
                }
            },
        }
        self.save()

    def save(self):
        self.put("db2/fixture/receipt.json", json.dumps(self.document).encode())
        from db2_route_fixture import route_fixture_table
        route_fixture_table(self.data, self.data / 'db2/fixture/Map.csv',
                            self.data / 'db2/fixture/receipt.json', 'wow')

    def graph(self):
        graph = ReceiptClosure(self.data, {}, "wow", "fixture")
        graph.seeds = {}
        return graph

    def rows(self, graph):
        return Catalogs(graph).index("Map")

    def test_only_readable_rows_qualify_without_promoting_whole_file(self):
        graph = self.graph()
        self.assertEqual(set(self.rows(graph)), {42})
        result = graph.run()
        self.assertEqual(result["summary"]["db2_policy_excluded_records"], 1)
        proof = result["db2_policy_exclusions"][0]
        self.assertEqual(proof["policy"], POLICY)
        self.assertEqual(
            proof["sections"],
            [{"index": 1, "key_id": MISSING_KEY, "records": 1, "copy_records": 0}],
        )
        inputs = {row["path"]: row for row in result["inputs"]}
        self.assertEqual(
            inputs["db2/fixture/Map.csv"]["identity_status"],
            "authenticated_readable_sections",
        )
        self.assertEqual(inputs["db2/fixture/Map.csv"]["actual_build"], "12.1.5.70448")
        self.assertIn(self.raw_path, inputs)
        self.assertFalse(
            json.loads((self.data / "db2/fixture/receipt.json").read_text())["tables"][
                "Map"
            ]["content_authenticated"]
        )
        self.assertFalse(
            any(
                row["code"] == "metadata_unreadable_records"
                for row in result["unresolved"]
            )
        )

    def test_build_info_controls_whether_the_census_has_a_keyring(self):
        census = self.document["tables"]["Map"]["readable_section_policy"]["key_census"]
        ring = census.pop("keyring")
        self.save()
        graph = self.graph()
        self.assertEqual(self.rows(graph), {})
        self.assertTrue(any("omits the declared keyring" in row[1] for row in graph.unresolved))

        info_path = census["build_info"]["path"]
        header, row = (self.data / info_path).read_text().splitlines()
        fields = row.split("|")
        fields[3] = ""
        census["build_info"] = self.put(info_path, (header + "\n" + "|".join(fields) + "\n").encode())
        self.save()
        graph = self.graph()
        self.assertEqual(set(self.rows(graph)), {42})
        self.assertEqual(graph.run()["db2_policy_exclusions"][0]["excluded_records"], 1)

        census["keyring"] = ring
        self.save()
        graph = self.graph()
        self.assertEqual(self.rows(graph), {})
        self.assertTrue(any("supplies an undeclared keyring" in row[1] for row in graph.unresolved))

    def test_each_excluded_section_keeps_its_key_and_record_count(self):
        self.prepare([(MISSING_KEY, 1), (SECOND_KEY, 2)])
        graph = self.graph()
        self.assertEqual(set(self.rows(graph)), {42})
        result = graph.run()
        self.assertEqual(result["summary"]["db2_policy_excluded_records"], 3)
        self.assertEqual(
            result["db2_policy_exclusions"][0]["sections"],
            [
                {"index": 1, "key_id": MISSING_KEY, "records": 1, "copy_records": 0},
                {"index": 2, "key_id": SECOND_KEY, "records": 2, "copy_records": 0},
            ],
        )

    def test_decrypted_zero_record_with_id_and_relation_is_not_an_exclusion(self):
        self.prepare([(MISSING_KEY, 1), (SECOND_KEY, 1)])
        raw = bytearray((self.data / self.raw_path).read_bytes())
        # Last section's packed record is zero, but its decrypted external ID
        # and relationship map identify a real row.
        struct.pack_into('<II', raw, 284 + 24, 4, 20)
        raw.extend(struct.pack('<6I', 43, 1, 1000, 1000, 1000, 0))
        table = self.document['tables']['Map']
        table['db2_sha256'] = self.put(self.raw_path, raw)['sha256']
        table['unreadable_records'] = 1
        table['rows'] = 2
        table['csv_sha256'] = self.put('db2/fixture/Map.csv',
            self.csv + b'43,DecryptedMap,1000\n')['sha256']
        table['extraction_warnings'] = table['extraction_warnings'][:1]
        census = table['readable_section_policy']['key_census']
        census['external'] = self.put('provenance/keys/WoW.txt',
            f'{SECOND_KEY} 33333333333333333333333333333333\n'.encode())
        self.save()
        graph = self.graph()
        self.assertEqual(set(self.rows(graph)), {42, 43})
        proof = graph.run()['db2_policy_exclusions'][0]
        self.assertEqual(proof['excluded_records'], 1)
        self.assertEqual(proof['sections'][0]['key_id'], MISSING_KEY)

    def test_unavailable_key_exclusion_does_not_depend_on_record_bytes(self):
        raw = bytearray((self.data / self.raw_path).read_bytes())
        start = struct.unpack_from('<I', raw, 244 + 8)[0]
        struct.pack_into('<I', raw, start, 12345)
        table = self.document['tables']['Map']
        table['db2_sha256'] = self.put(self.raw_path, raw)['sha256']
        self.save()
        graph = self.graph()
        self.assertEqual(set(self.rows(graph)), {42})
        self.assertEqual(graph.run()['db2_policy_exclusions'][0]['excluded_records'], 1)

    def test_newly_available_key_refuses_exclusion_even_with_updated_census_hash(self):
        raw = f"{MISSING_KEY} 33333333333333333333333333333333\n".encode()
        census = self.document["tables"]["Map"]["readable_section_policy"]["key_census"]
        census["external"] = self.put("provenance/keys/WoW.txt", raw)
        self.save()
        graph = self.graph()
        self.assertEqual(self.rows(graph), {})
        self.assertTrue(
            any(
                POLICY in reason and MISSING_KEY in reason
                for _, reason, _ in graph.unresolved
            )
        )

    def test_unproven_partial_source_is_never_parsed(self):
        original = copy.deepcopy(self.document)
        for failure in [
            "wrong_raw_hash",
            "unkeyed_section",
            "missing_warning",
            "unexplained_record",
            "wrong_layout",
            "wrong_census_product",
            "older_census",
            "unknown_policy",
        ]:
            with self.subTest(failure=failure):
                self.prepare([(MISSING_KEY, 1)])
                table = self.document["tables"]["Map"]
                policy = table["readable_section_policy"]
                if failure == "wrong_raw_hash":
                    self.put(
                        self.raw_path,
                        (self.data / self.raw_path).read_bytes() + b"changed",
                    )
                elif failure == "unkeyed_section":
                    raw = bytearray((self.data / self.raw_path).read_bytes())
                    struct.pack_into("<Q", raw, 244, 0)
                    table["db2_sha256"] = digest(raw)
                    self.put(self.raw_path, raw)
                elif failure == "missing_warning":
                    table["extraction_warnings"] = []
                elif failure == "unexplained_record":
                    table["unreadable_records"] = 2
                elif failure == "wrong_layout":
                    table["layout"] = "87654321"
                elif failure == "wrong_census_product":
                    policy["key_census"]["product"] = "wow_classic_beta"
                elif failure == "older_census":
                    policy["key_census"]["build"] = "12.1.5.70391"
                else:
                    policy["name"] = "ACCEPT_ANY_PARTIAL"
                self.save()
                graph = self.graph()
                self.assertEqual(self.rows(graph), {})
        self.document = original

    def test_encrypted_section_counts_base_and_copy_rows_separately(self):
        # Production SpellVisual section1 has three encrypted records and two copies.
        self.prepare([(MISSING_KEY, 3)], copies=2)
        graph = self.graph()
        self.assertEqual(set(self.rows(graph)), {42})
        result = graph.run()
        self.assertEqual(result["summary"]["db2_policy_excluded_records"], 3)
        self.assertEqual(result["summary"].get("db2_policy_excluded_copy_records"), 2)
        self.assertEqual(result["summary"].get("db2_policy_excluded_rows"), 5)
        proof = result["db2_policy_exclusions"][0]
        self.assertEqual(proof.get("excluded_copy_records"), 2)
        self.assertEqual(proof["sections"][0].get("copy_records"), 2)
        self.assertEqual(set(self.rows(graph)), {42})

    def test_key_census_drift_invalidates_previously_qualified_rows(self):
        graph = self.graph()
        self.assertEqual(set(self.rows(graph)), {42})
        self.put(
            "provenance/keys/WoW.txt",
            f"{MISSING_KEY} 33333333333333333333333333333333\n".encode(),
        )
        self.assertEqual(self.rows(graph), {})
        result = graph.run()
        self.assertEqual(result["summary"]["db2_policy_excluded_records"], 0)
        self.assertTrue(
            any(row["code"] == "receipt_input_changed" for row in result["unresolved"])
        )


if __name__ == "__main__":
    unittest.main()
