"""A selected material receipt never admits an entire runtime CSV."""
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
    MATERIAL_IDENTITY, MATERIAL_RAW, MATERIAL_RECEIPT, MATERIAL_TABLE,
    material_tuple_hash,
)
from closure_receipts import ReceiptClosure
from closure_seeds import Catalogs


def material_db2(rows):
    start = 204 + 40 + 2 * 28
    data = bytearray(start)
    data[:4] = b"WDC5"
    struct.pack_into("<6I", data, 136, len(rows), 2, 8, 0, 0, 0xBE9767E9)
    struct.pack_into("<HH7I", data, 172, 4, 0, 2, 0, 0, 48, 0, 0, 1)
    struct.pack_into("<Q8I", data, 204, 0, start, len(rows), 0,
                     start + 8 * len(rows), 4 * len(rows), 0, 0, 0)
    for i in range(2):
        struct.pack_into("<HH5I", data, 252 + 24 * i, i * 32, 32, 0, 0, 0, 0, 0)
    for _, target, resource in rows:
        data.extend(struct.pack("<II", target, resource))
    for identity, _, _ in rows:
        data.extend(struct.pack("<I", identity))
    return bytes(data)


class MaterialRowReceiptTests(unittest.TestCase):
    def test_appearance_admits_only_listed_equal_tuples(self):
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            source = [[7519, 5, 1083031], [104354, 5, 1082519], [203457, 23, 56350]]
            raw = material_db2(source)
            selected = [source[0], source[2]]
            document = dict(identity=MATERIAL_IDENTITY, fdid=3459652,
                            encoding_key='a' * 32, content_key=hashlib.md5(raw).hexdigest(),
                            raw_sha256=hashlib.sha256(raw).hexdigest(), layout='BE9767E9',
                            rows=selected, rows_sha256=material_tuple_hash(selected))
            files = {
                MATERIAL_RAW: raw,
                MATERIAL_RECEIPT: json.dumps(document).encode(),
                MATERIAL_TABLE: b'ID,ChrModelTextureTargetID,MaterialResourcesID\n'
                                b'7519,5,1083031\n104354,5,1082519\n203457,8,56350\n',
            }
            for relative, payload in files.items():
                path = data / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(payload)
            graph = ReceiptClosure(data, {}, 'wow_classic_beta', 'forever')
            graph.seeds = {}
            appearance = DisplayAppearanceReferences(graph, Catalogs(graph))
            self.assertEqual(appearance.required('ChrCustomizationMaterial', 7519)['MaterialResourcesID'], '1083031')
            self.assertIsNone(appearance.required('ChrCustomizationMaterial', 203457))
            self.assertIsNone(appearance.required('ChrCustomizationMaterial', 104354))
            self.assertEqual(graph.inputs[MATERIAL_TABLE]['identity_status'], 'authenticated_selected_rows')
            self.assertEqual(graph.inputs[MATERIAL_TABLE]['admitted_rows'], 1)
            self.assertIsNone(graph.inputs[MATERIAL_TABLE]['actual_build'])
            self.assertEqual(graph.inputs[MATERIAL_TABLE]['row_actual_build'], '1.60.1.70450')
            self.assertFalse(graph.verify_metadata(data / MATERIAL_TABLE, 'ChrCustomizationMaterial'))
            self.assertEqual(graph.inputs[MATERIAL_TABLE]['identity_status'], 'authenticated_selected_rows')
            self.assertEqual({reason for code, reason, *_ in graph.unresolved if code == 'missing_metadata_row'},
                             {'ChrCustomizationMaterial ID=203457', 'ChrCustomizationMaterial ID=104354'})


if __name__ == '__main__':
    unittest.main()
