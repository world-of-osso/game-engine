"""Selected missing audit metadata and exact model resource receipts."""
import hashlib
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from closure_nonmodel_receipts import (
    EXTRA_TABLE, ITEM_MATERIAL_TABLE, MATERIAL_IDENTITY, MODEL_MATERIAL_TABLE,
    MODEL_TABLE, OPTION_TABLE, ROW_RECEIPTS, selected_tuple_hash,
)
from closure_appearance import DisplayAppearanceReferences
from closure_receipts import ReceiptClosure
from closure_seeds import Catalogs


def fixed_source(layout, rows, widths, *, inline, parent_index=None, keyed=False):
    """One clear fixed-record section, optionally one unavailable keyed section."""
    size = sum(widths) // 8
    count = 2 if keyed else 1
    start = 204 + count * 40 + len(widths) * 28
    raw = bytearray(start)
    raw[:4] = b'WDC5'
    struct.pack_into('<6I', raw, 136, len(rows) + int(keyed), len(widths), size, 0, 0, layout)
    struct.pack_into('<HH7I', raw, 172, 0 if inline is not None else 4, inline or 0,
                     len(widths), 0, int(parent_index is not None), len(widths) * 24, 0, 0, count)
    ids = b'' if inline is not None else struct.pack(f'<{len(rows)}I', *(r[0] for r in rows))
    relations = b''
    if parent_index is not None:
        parents = [r[1][parent_index] if parent_index >= 0 else r[2] for r in rows]
        relations = struct.pack('<III', len(rows), min(parents), max(parents)) + b''.join(
            struct.pack('<II', parent, i) for i, parent in enumerate(parents))
    struct.pack_into('<Q8I', raw, 204, 0, start, len(rows), 0, start+size*len(rows),
                     len(ids), len(relations), 0, 0)
    offset = 0
    infos = 204 + count * 40 + 4 * len(widths)
    for i, width in enumerate(widths):
        struct.pack_into('<HH5I', raw, infos + 24*i, offset, width, 0, 0, 0, 0, 0)
        offset += width
    for _, values, _ in rows:
        for value, width in zip(values, widths):
            raw.extend(value.to_bytes(width//8, 'little'))
    raw.extend(ids + relations)
    if not keyed:
        return bytes(raw), None
    # Deliberately opaque encrypted record. The missing range includes the
    # external ID and relationship data when those fields are present.
    key = 0x057DC814574BD5B6
    start_keyed = len(raw)
    id_size = 0 if inline is not None else 4
    relation_size = 0 if parent_index is None else 20
    struct.pack_into('<Q8I', raw, 244, key, start_keyed, 1, 0, start_keyed+size,
                     id_size, relation_size, 0, 0)
    hidden_size = size + id_size + relation_size
    blocks = [b'N' + raw, b'E\x08' + key.to_bytes(8, 'little') + b'opaque']
    sizes = [len(raw), hidden_size]
    header = b'BLTE' + struct.pack('>I', 12+24*2) + b'\x0f\0\0\x02'
    header += b''.join(struct.pack('>II', len(b), n) + hashlib.md5(b).digest()
                       for b,n in zip(blocks,sizes))
    return bytes(raw) + bytes(hidden_size), (header + b''.join(blocks), hashlib.md5(header).hexdigest())


def write_receipt(data, relative, raw, selected, envelope=None):
    receipt_path, proof_path, fdid, fields = ROW_RECEIPTS[relative]
    document = dict(identity=MATERIAL_IDENTITY, fdid=fdid, encoding_key='b'*32,
                    raw_sha256=hashlib.sha256(raw).hexdigest(), content_key=hashlib.md5(raw).hexdigest(),
                    layout=f'{struct.unpack_from("<I",raw,156)[0]:08X}', rows=selected,
                    rows_sha256=selected_tuple_hash(fields,selected))
    payload = raw
    if envelope:
        payload, key = envelope
        document.update(source_mode='clear_sections', encoding_key=key, content_key='a'*32,
                        encoded_sha256=hashlib.sha256(payload).hexdigest(), decoded_size=len(raw), unreadable_records=1)
    for name, contents in ((receipt_path,json.dumps(document).encode()),(proof_path,payload)):
        dest=data/name
        dest.parent.mkdir(parents=True,exist_ok=True)
        dest.write_bytes(contents)
    return data/proof_path


class ResidualRowTests(unittest.TestCase):
    def test_source_only_extra_admits_only_exact_clear_rows(self):
        rows = [(162126,[162126,7,0,0,0,1063920,1067115],None),
                (162159,[162159,95,1,0,0,0,1067116],None)]
        raw, envelope = fixed_source(0x4D9FE25C,rows,[32]*7,inline=0,keyed=True)
        with tempfile.TemporaryDirectory() as tmp:
            data=Path(tmp)
            proof=write_receipt(data,EXTRA_TABLE,raw,[rows[0][1]],envelope)
            graph=ReceiptClosure(data,{},'wow_classic_beta','forever')
            appearance=DisplayAppearanceReferences(graph,Catalogs(graph))
            match=appearance.required('CreatureDisplayInfoExtra',162126)
            self.assertEqual(match['HDBakeMaterialResourcesID'],'1067115')
            self.assertIsNone(appearance.required('CreatureDisplayInfoExtra',162159))
            self.assertIsNone(appearance.required('CreatureDisplayInfoExtra',999999))
            self.assertFalse((data/EXTRA_TABLE).exists())
            entry = graph.inputs[ROW_RECEIPTS[EXTRA_TABLE][0]]
            self.assertEqual(entry['identity_status'], 'authenticated_selected_rows')
            self.assertEqual(entry['row_source_mode'], 'clear_sections')
            self.assertEqual(entry['unreadable_source_records'], 1)
            # Any changed ciphertext invalidates the entire receipt before row admission.
            proof.write_bytes(proof.read_bytes()[:-1]+b'!')
            graph=ReceiptClosure(data,{},'wow_classic_beta','forever')
            self.assertEqual(Catalogs(graph).rows('CreatureDisplayInfoExtra'),[])
            self.assertTrue(any(c=='missing_metadata_receipt' for c,_,_ in graph.unresolved))

    def test_clear_receipt_rejects_encrypted_span_that_overlaps_clear_rows(self):
        values = [162126, 7, 0, 0, 0, 1063920, 1067115]
        raw, envelope = fixed_source(0x4D9FE25C, [(162126, values, None)], [32]*7, inline=0, keyed=True)
        # Rebuild every fixture digest around an envelope whose keyed section
        # claims bytes inside a readable record. Authentic chunk hashes alone
        # must not qualify that row.
        raw = bytearray(raw)
        start = struct.unpack_from('<I', raw, 252)[0]
        struct.pack_into('<I', raw, 252, start - 4)
        encoded = bytearray(envelope[0])
        header_size = struct.unpack_from('>I', encoded, 4)[0]
        compressed = struct.unpack_from('>I', encoded, 12)[0]
        encoded[header_size+1:header_size+compressed] = raw[:start]
        encoded[20:36] = hashlib.md5(encoded[header_size:header_size+compressed]).digest()
        envelope = bytes(encoded), hashlib.md5(encoded[:header_size]).hexdigest()
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            write_receipt(data, EXTRA_TABLE, raw, [values], envelope)
            graph = ReceiptClosure(data, {}, 'wow_classic_beta', 'forever')
            self.assertEqual(Catalogs(graph).rows('CreatureDisplayInfoExtra'), [])
            self.assertTrue(any('overlap' in reason for _, reason, _ in graph.unresolved))

    def test_model_row_requires_matching_geo_box_and_resource(self):
        geo_box = struct.pack('<6f',-0.174945012,-0.0248363558,-0.0914241076,0.878679037,0.0505923294,0.121366613)
        source = [(142631,[int.from_bytes(geo_box,'little'),142631,0,0,17318],17318),
                  (137240,[int.from_bytes(geo_box,'little'),137240,0,0,17490],17490),
                  (145095,[0,145095,0,0,16726],16726)]
        raw,_=fixed_source(0x2AE4E788,source,[192,32,32,32,32],inline=1,parent_index=4)
        selected=[[i,*struct.unpack('<6I',v[0].to_bytes(24,'little')),*v[2:]] for i,v,_ in sorted(source[:2])]
        with tempfile.TemporaryDirectory() as tmp:
            data=Path(tmp)
            write_receipt(data,MODEL_TABLE,raw,selected)
            p=data/MODEL_TABLE;p.parent.mkdir(parents=True);p.write_text(
                'FileDataID,GeoBox_0,GeoBox_1,GeoBox_2,GeoBox_3,GeoBox_4,GeoBox_5,Flags,LodCount,ModelResourcesID\n'
                '142631,-0.174945012,-0.0248363558,-0.0914241076,0.878679037,0.0505923294,0.121366613,0,0,17318\n'
                '137240,0,0,0,0,0,0,0,0,17490\n'
                '145095,0,0,0,0,0,0,0,0,16726\n')
            graph=ReceiptClosure(data,{},'wow_classic_beta','forever')
            rows=Catalogs(graph).index('ModelFileData',key='FileDataID')
            self.assertEqual(set(rows),{142631})
            self.assertEqual(rows[142631]['ModelResourcesID'],'17318')
            self.assertFalse(graph.verify_metadata(p,'ModelFileData'))

    def test_clear_option_receipt_supplies_only_selected_parent_choices(self):
        source = [(918731, [80, 1176], 162126), (918732, [81, 1185], 162126),
                  (918733, [82, 1199], 162159)]
        raw, envelope = fixed_source(0x2F331C33, source, [32, 32], inline=None,
                                     parent_index=-1, keyed=True)
        selected = [[identity, *values, parent] for identity, values, parent in source[:2]]
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            write_receipt(data, OPTION_TABLE, raw, selected, envelope)
            graph = ReceiptClosure(data, {}, 'wow_classic_beta', 'forever')
            appearance = DisplayAppearanceReferences(graph, Catalogs(graph))
            options = appearance.grouped('CreatureDisplayInfoOption', 'CreatureDisplayInfoExtraID')
            self.assertEqual([r['ChrCustomizationChoiceID'] for r in options[162126]], ['1176', '1185'])
            self.assertNotIn(162159, options)
            self.assertFalse((data / OPTION_TABLE).exists())
            self.assertFalse(graph.unresolved)

    def test_model_material_receipt_uses_authored_parent(self):
        source=[(57254,[22971,2,0],8104),(57279,[23069,2,0],2704)]
        raw,envelope=fixed_source(0x52510D63,source,[32]*3,inline=None,parent_index=-1,keyed=True)
        with tempfile.TemporaryDirectory() as tmp:
            data=Path(tmp)
            write_receipt(data,MODEL_MATERIAL_TABLE,raw,[[57254,22971,2,0,8104]],envelope)
            graph=ReceiptClosure(data,{},'wow_classic_beta','forever')
            self.assertEqual(Catalogs(graph).rows('ItemDisplayInfoModelMatRes'),[{
                'ID':'57254','MaterialResourcesID':'22971','TextureType':'2','ModelIndex':'0','ItemDisplayInfoID':'8104'}])


if __name__=='__main__':
    unittest.main()
