"""Explicit requirements for tests that use private, pinned input files."""
import os
from pathlib import Path


def require_fixture_path(variable, description):
    value = os.environ.get(variable)
    if not value:
        raise RuntimeError(f'Set {variable} to {description} to run this test')
    path = Path(value)
    if not path.exists():
        raise FileNotFoundError(f'{variable}={path}: missing {description}')
    return path


def require_db2_definitions(table):
    root = require_fixture_path('DB2_TEST_DEFINITIONS', f'a pinned WoWDBDefs definitions directory containing {table}.dbd for the retained DB2 fixture')
    path = root / f'{table}.dbd'
    if not path.is_file():
        raise FileNotFoundError(f'DB2_TEST_DEFINITIONS={root}: missing exact layout definition {path.name}')
    return root


def require_db2_fixture(path):
    if not path.is_file():
        raise FileNotFoundError(f'Missing pinned raw DB2 test fixture: {path}')
    return path
