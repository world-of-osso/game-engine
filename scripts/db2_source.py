"""Build identity of authenticated, exported Retail DB2 sources."""
from contextlib import contextmanager
import hashlib
import io
import json
from pathlib import Path
import re


RUNTIME_PRODUCTS = {'active': {'wow'}, 'forever': {'wowf', 'wow_classic_beta'}}


def route_receipt_path(data, index, name, route):
    path = Path(route['receipt'])
    allowed = path.is_relative_to('db2') or path.is_relative_to('provenance/db2-migration')
    if not allowed or '..' in path.parts or path.name != 'receipt.json':
        raise ValueError(f'{index}: invalid receipt path for {name}: {path}')
    receipt = data / path
    if not receipt.is_file():
        raise FileNotFoundError(f'{index}: {name} requires {receipt}')
    return receipt


def routed_csv_source(path):
    path = Path(path)
    if path.suffix != '.csv':
        return None
    for catalog in path.parents:
        if catalog.name in RUNTIME_PRODUCTS and catalog.parent.name == 'db2':
            break
    else:
        return None
    index = catalog / 'receipt-routes.json'
    name = path.relative_to(catalog).as_posix()
    route = json.loads(index.read_text())['tables'].get(name)
    if route is None:
        raise ValueError(f'{index}: no tables route for {name}')
    receipt = route_receipt_path(catalog.parent.parent, index, name, route)
    document = json.loads(receipt.read_text())
    identity = document['identity']
    product = route['product']
    if (product not in RUNTIME_PRODUCTS[catalog.name] or identity.get('product') != product
            or not re.fullmatch(r'[0-9]+(?:\.[0-9]+){3}', identity.get('build', ''))
            or not re.fullmatch(r'[0-9a-fA-F]{32}', identity.get('build_key', ''))):
        raise ValueError(f'{receipt}: invalid source identity for {name}')
    digest = document['tables'].get(path.stem, {}).get('csv_sha256', '')
    if not re.fullmatch(r'[0-9a-fA-F]{64}', digest):
        raise ValueError(f'{receipt}: invalid CSV SHA-256 for {name}')
    return identity, digest.lower()


@contextmanager
def open_csv_bytes(path):
    """Check routed runtime CSV bytes before reading; explicit historical paths are pinned."""
    path = Path(path)
    selected = routed_csv_source(path)
    with path.open('rb') as source:
        if selected is not None:
            _, expected = selected
            actual = hashlib.file_digest(source, 'sha256').hexdigest()
            if actual != expected:
                raise ValueError(f'{path}: SHA-256 differs from routed receipt')
            source.seek(0)
        yield source


@contextmanager
def open_csv(path, *, encoding='utf-8-sig'):
    with open_csv_bytes(path) as source, io.TextIOWrapper(source, encoding=encoding, newline='') as text:
        yield text


def source_identity(directory):
    receipt = json.loads((Path(directory) / 'receipt.json').read_text())
    identity = receipt['identity']
    if identity['product'] != 'wow':
        raise ValueError(f'{directory}: expected Retail DB2 source')
    return identity


def active_directory(data):
    directory = Path(data) / 'db2/active'
    source_identity(directory)
    return directory
