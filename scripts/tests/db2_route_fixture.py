"""Declare receipt routes for file-backed runtime fixtures."""

import hashlib
import json
from pathlib import Path
import shutil
import tempfile


def stage_retail_csv_fixture(source, data):
    active = data / 'db2/active'
    active.mkdir(parents=True)
    for path in source.glob('*.csv'):
        shutil.copy2(path, active / path.name)
    write_retail_csv_routes(data)
    return active


def temporary_retail_csv_fixture(source, cleanup):
    directory = tempfile.TemporaryDirectory()
    cleanup(directory.cleanup)
    return stage_retail_csv_fixture(source, Path(directory.name))


def write_retail_csv_routes(data, directory=None, build='12.1.5.70448', product='wow'):
    directory = directory or data / 'db2/active'
    receipt = directory / 'receipt.json'
    files = list(directory.glob('*.csv'))
    tables = {path.stem: {'csv_sha256': hashlib.sha256(path.read_bytes()).hexdigest()} for path in files}
    receipt.write_text(json.dumps({'identity': {'product': product, 'build': build, 'build_key': 'a' * 32},
                                   'tables': tables}))
    route = {'receipt': receipt.relative_to(data).as_posix(), 'product': product}
    (directory / 'receipt-routes.json').write_text(json.dumps({'tables': dict.fromkeys((p.name for p in files), route)}))


def route_fixture_table(data, path, receipt, product, section='tables'):
    if path.is_relative_to(data / 'db2') and len(path.relative_to(data).parts) >= 3:
        catalog = data / 'db2' / path.relative_to(data).parts[1]
        key = str(path.relative_to(catalog))
    else:
        catalog = None
    if catalog is None:
        if section != 'aliases':
            return
        catalog, key = data / 'db2/active', path.name
    index = catalog / 'receipt-routes.json'
    routes = json.loads(index.read_text()) if index.exists() else {}
    routes.setdefault(section, {})[key] = {
        'receipt': str(receipt.relative_to(data)), 'product': product,
    }
    index.write_text(json.dumps(routes))
