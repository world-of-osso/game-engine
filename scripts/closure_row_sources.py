"""Exact clear-section WDC5 proof from a retained, content-addressed BLTE envelope.

This is row admission, not a whole DB2 CKey match or an encrypted-section waiver.
Never decode an encrypted chunk as a row; require its entire range to correspond
exactly to a keyed fixed-record section before decoding the clear records.
"""

import hashlib
import struct
import zlib

from closure_casc import take
from server_db2 import db2_casc


def decode_clear_chunks(encoded, encoding_key):
    header_size = struct.unpack_from('>I', encoded, 4)[0]
    count = int.from_bytes(take(encoded, 9, 3), 'big')
    if (encoded[:4] != b'BLTE' or not count or header_size != 12 + 24 * count
            or hashlib.md5(take(encoded, 0, header_size)).hexdigest() != encoding_key):
        raise ValueError('invalid clear-section BLTE envelope identity')
    offset = header_size
    plain = bytearray()
    encrypted = []
    for index in range(count):
        compressed, size = struct.unpack_from('>II', encoded, 12 + 24 * index)
        block = take(encoded, offset, compressed)
        if hashlib.md5(block).digest() != take(encoded, 20 + 24 * index, 16):
            raise ValueError(f'BLTE chunk {index} checksum mismatch')
        if block[:1] == b'E':
            if block[1:2] != b'\x08':
                raise ValueError(f'BLTE chunk {index} has invalid encrypted key width')
            key = int.from_bytes(take(block, 2, 8), 'little')
            encrypted.append((key, len(plain), len(plain) + size))
            decoded = bytes(size)
        elif block[:1] == b'N':
            decoded = block[1:]
        elif block[:1] == b'Z':
            try:
                decoded = zlib.decompress(block[1:])
            except zlib.error as error:
                raise ValueError(f'BLTE chunk {index} decompression failed') from error
        else:
            raise ValueError(f'unsupported BLTE chunk {index} mode')
        if len(decoded) != size:
            raise ValueError(f'BLTE chunk {index} decoded size mismatch')
        plain.extend(decoded)
        offset += compressed
    if offset != len(encoded) or not encrypted:
        raise ValueError('invalid clear-section BLTE extent')
    return bytes(plain), encrypted


def verify_encrypted_extents(raw, encrypted):
    header = db2_casc.read_header(raw)
    if header['flags'] not in {0, 4}:
        raise ValueError('clear-section receipt requires fixed-record WDC5')
    size = header['record_size']
    section_count = header['section_count']
    metadata_end = (204 + 40 * section_count + 4 * header['field_count']
                    + header['info_size'] + header['pallet_size'] + header['common_size'])
    keyed = []
    spans = []
    for index in range(section_count):
        section = struct.unpack_from('<Q8I', raw, 204 + 40 * index)
        key, start, count, strings, _, ids, relations, _, copies = section
        db2_casc.validate_fixed_section(raw, section, size)
        end = start + count * size + strings + ids + 8 * copies + relations
        if start < metadata_end:
            raise ValueError('DB2 section overlaps decoding metadata')
        spans.append((start, end))
        if key and end > start:
            keyed.append((key, start, end))
    spans.sort()
    if any(left[1] > right[0] for left, right in zip(spans, spans[1:])):
        raise ValueError('DB2 record sections overlap')
    if sorted(keyed) != sorted(encrypted):
        raise ValueError('BLTE encrypted ranges do not equal the keyed DB2 sections')


def clear_section_db2(encoded, document):
    if hashlib.sha256(encoded).hexdigest() != document['encoded_sha256']:
        raise ValueError('clear-section encoded SHA-256 mismatch')
    raw, encrypted = decode_clear_chunks(encoded, document['encoding_key'])
    if (len(raw) != document['decoded_size']
            or hashlib.sha256(raw).hexdigest() != document['raw_sha256']):
        raise ValueError('clear-section decoded inventory differs')
    verify_encrypted_extents(raw, encrypted)
    return raw
