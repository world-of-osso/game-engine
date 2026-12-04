"""Declare receipt routes for file-backed runtime fixtures."""

import json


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
