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


def write_retail_csv_routes(data, directory=None, build='12.1.5.70448'):
    directory = directory or data / 'db2/active'
    receipt = directory / 'receipt.json'
    files = list(directory.glob('*.csv'))
    tables = {path.stem: {'csv_sha256': hashlib.sha256(path.read_bytes()).hexdigest()} for path in files}
    receipt.write_text(json.dumps({'identity': {'product': 'wow', 'build': build, 'build_key': 'a' * 32},
                                   'tables': tables}))
    route = {'receipt': receipt.relative_to(data).as_posix(), 'product': 'wow'}
    (directory / 'receipt-routes.json').write_text(json.dumps({'tables': dict.fromkeys((p.name for p in files), route)}))


def route_fixture_table(data, path, receipt, product, section='tables'):
    for directory in ('db2/active', 'db2/forever'):
        catalog = data / directory
        if path.is_relative_to(catalog):
            key = str(path.relative_to(catalog))
            break
    else:
        if section != 'aliases':
            return
        catalog, key = data / 'db2/active', path.name
    index = catalog / 'receipt-routes.json'
    routes = json.loads(index.read_text()) if index.exists() else {}
    routes.setdefault(section, {})[key] = {
        'receipt': str(receipt.relative_to(data)), 'product': product,
    }
    index.write_text(json.dumps(routes))
