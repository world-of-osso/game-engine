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


def require_db2_definitions():
    return require_fixture_path('DB2_TEST_DEFINITIONS', 'a pinned WoWDBDefs definitions directory matching the DB2 fixtures')
