"""Selected TextureFileData tuples qualify only their exact material joins."""
import hashlib
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from closure_appearance import DisplayAppearanceReferences
from closure_nonmodel_receipts import (
    MATERIAL_IDENTITY, TEXTURE_FIELDS, TEXTURE_RAW, TEXTURE_RECEIPT, TEXTURE_TABLE,
    selected_tuple_hash,
)
from closure_receipts import ReceiptClosure
from closure_seeds import Catalogs


def texture_db2(rows):
    start = 204 + 40 + 3 * 28
    data = bytearray(start)
    data[:4] = b"WDC5"
    struct.pack_into("<6I", data, 136, len(rows), 3, 12, 0, 0x1A473014, 0xBD7C74C2)
    struct.pack_into("<HH7I", data, 172, 0, 0, 3, 0, 1, 72, 0, 0, 1)
    relation_size = 12 + 8 * len(rows)
    struct.pack_into("<Q8I", data, 204, 0, start, len(rows), 0,
                     start + 12 * len(rows), 0, relation_size, 0, 0)
    for i in range(3):
        struct.pack_into("<HH5I", data, 256 + 24 * i, i * 32, 32, 0, 0, 0, 0, 0)
    for row in rows:
        data.extend(struct.pack("<III", *row))
    resources = [row[2] for row in rows]
    data.extend(struct.pack("<III", len(rows), min(resources), max(resources)))
    for i, resource in enumerate(resources):
        data.extend(struct.pack("<II", resource, i))
    return bytes(data)


class TextureRowReceiptTests(unittest.TestCase):
    def prepare(self, data, source, selected, runtime):
        raw = texture_db2(source)
        document = dict(identity=MATERIAL_IDENTITY, fdid=982459,
                        encoding_key='b' * 32, content_key=hashlib.md5(raw).hexdigest(),
                        raw_sha256=hashlib.sha256(raw).hexdigest(), layout='BD7C74C2',
                        rows=selected, rows_sha256=selected_tuple_hash(TEXTURE_FIELDS, selected))
        files = {
            TEXTURE_RAW: raw,
            TEXTURE_RECEIPT: json.dumps(document).encode(),
            TEXTURE_TABLE: (','.join(TEXTURE_FIELDS) + '\n' + ''.join(
                ','.join(map(str, row)) + '\n' for row in runtime)).encode(),
        }
        for relative, payload in files.items():
            path = data / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(payload)
        graph = ReceiptClosure(data, {}, 'wow_classic_beta', 'forever')
        graph.seeds = {}
        return graph, DisplayAppearanceReferences(graph, Catalogs(graph))

    def test_material_join_admits_only_selected_exact_texture_rows(self):
        source = [[1098086, 0, 207341], [1098087, 0, 207342], [1098088, 0, 207343], [117401, 0, 3616]]
        selected = source[:3]
        # Same FDID/resource with changed UsageType; same FDID/tuple with an
        # additional runtime variant for the resource; equal but unlisted row.
        runtime = [source[0], [1098087, 1, 207342], source[2], source[3], [1098089, 0, 207343]]
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            graph, appearance = self.prepare(data, source, selected, runtime)
            for resource in (207341, 207342, 207343, 3616):
                appearance.seed_material(resource, 'NPC customization')
            self.assertEqual({row['fdid'] for row in graph.assets.values()}, {1098086})
            self.assertEqual({reason for code, reason, _ in graph.unresolved if code == 'missing_metadata_row'}, {
                'NPC customization MaterialResourcesID=207342',
                'NPC customization MaterialResourcesID=207343',
                'NPC customization MaterialResourcesID=3616',
            })
            entry = graph.inputs[TEXTURE_TABLE]
            self.assertEqual(entry['identity_status'], 'authenticated_selected_rows')
            self.assertEqual(entry['admitted_rows'], 1)
            self.assertIsNone(entry['actual_build'])
            self.assertEqual(entry['row_actual_build'], '1.60.1.70450')
            self.assertFalse(graph.verify_metadata(data / TEXTURE_TABLE, 'TextureFileData'))
            self.assertEqual(entry['identity_status'], 'authenticated_selected_rows')

    def test_receipt_extension_resolves_shared_item_material_resource(self):
        from closure_nonmodel_receipts import ITEM_MATERIAL_TABLE
        from closure_seeds import seed_item_display_rows_from_tables
        from db2_route_fixture import write_retail_csv_routes
        from test_closure_residual_rows import fixed_source, write_receipt

        source = [[7743333, 0, 1103712], [7743347, 0, 1103726], [7743348, 0, 1103727]]
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            self.prepare(data, source, source[:1], source)
            table = data / ITEM_MATERIAL_TABLE
            table.write_text('ID,ComponentSection,MaterialResourcesID,ItemDisplayInfoID\n'
                             '1442647,6,1103726,735350\n1460635,6,1103726,748219\n')
            material_rows = [(1442647, [6, 1103726], 735350), (1460635, [6, 1103726], 748219)]
            raw, envelope = fixed_source(0xAA462C0E, material_rows, [32, 32], inline=None,
                                         parent_index=-1, keyed=True)
            write_receipt(data, ITEM_MATERIAL_TABLE, raw,
                          [[identity, *values, parent] for identity, values, parent in material_rows], envelope)
            (table.parent / 'ItemDisplayInfo.csv').write_text(
                'ID,ModelMaterialResourcesID_0\n735350,1103712\n748219,0\n')
            write_retail_csv_routes(data, table.parent, build='1.60.1.70450', product='wow_classic_beta')
            receipt = table.parent / 'receipt.json'
            document = json.loads(receipt.read_text())
            document['tables']['ItemDisplayInfo']['content_authenticated'] = True
            receipt.write_text(json.dumps(document))

            def seed():
                graph = ReceiptClosure(data, {}, 'wow_classic_beta', 'forever')
                seed_item_display_rows_from_tables(graph, Catalogs(graph), [735350, 748219])
                return graph

            missing = {f'item display {display} MaterialResourcesID=1103726' for display in (735350, 748219)}
            before = seed()
            self.assertEqual({r['fdid'] for r in before.assets.values()}, {7743333})
            self.assertEqual({reason for code, reason, _ in before.unresolved if code == 'missing_metadata_row'}, missing)
            runtime_bytes = (data / TEXTURE_TABLE).read_bytes()
            write_receipt(data, TEXTURE_TABLE, texture_db2(source), source[:2])
            after = seed()
            self.assertEqual({r['fdid'] for r in after.assets.values()}, {7743333, 7743347})
            self.assertFalse(missing & {reason for _, reason, _ in after.unresolved})
            shared = next(r for r in after.assets.values() if r['fdid'] == 7743347)
            self.assertEqual(shared['edges'], {(None, f'item display {display} MaterialResourcesID 1103726')
                                               for display in (735350, 748219)})
            self.assertEqual((data / TEXTURE_TABLE).read_bytes(), runtime_bytes)

    def test_bake_resource_is_admitted_only_as_an_exact_complete_group(self):
        source = [[8270160, 0, 1132659], [8270161, 2, 1132659]]
        variants = (source, source[:1], [source[0], [8270161, 1, 1132659]])
        for runtime in variants:
            with self.subTest(runtime=runtime), tempfile.TemporaryDirectory() as tmp:
                graph, appearance = self.prepare(Path(tmp), source, source, runtime)
                appearance.seed_material(1132659, 'authored HD bake')
                expected = {8270160, 8270161} if runtime == source else set()
                self.assertEqual({r['fdid'] for r in graph.assets.values()}, expected)
                self.assertEqual(bool(graph.unresolved), not expected)

    def test_receipt_cannot_omit_source_variants_or_change_raw_tuple(self):
        source = [[1098086, 0, 207341], [1098087, 0, 207341], [1098088, 0, 207343]]
        for selected in ([source[0]], [[1098088, 1, 207343]]):
            with self.subTest(selected=selected), tempfile.TemporaryDirectory() as tmp:
                graph, appearance = self.prepare(Path(tmp), source, selected, selected)
                appearance.seed_material(selected[0][2], 'NPC customization')
                self.assertFalse(graph.assets)
                self.assertTrue(any(code == 'missing_metadata_receipt' for code, _, _ in graph.unresolved))


if __name__ == '__main__':
    unittest.main()
