"""Validate the bundle-time listfile index without rewriting its bytes."""

from contextlib import closing
import hashlib
from pathlib import Path
import sqlite3

INDEX = Path('cache/runtime-listfile.sqlite')
DIGEST = Path('cache/runtime-listfile.sha256')
SOURCE = Path('community-listfile.csv')
RUNTIME_LISTFILE_FILES = frozenset((INDEX, DIGEST))


def sha256(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def verify_runtime_listfile(data, *, read_paths=False):
    index, digest = data / INDEX, data / DIGEST
    if sha256(index) != digest.read_text().strip():
        raise ValueError(f'Shipped listfile SHA-256 differs: {index}')
    try:
        uri = index.resolve().as_uri() + '?mode=ro&immutable=1'
        with closing(sqlite3.connect(uri, uri=True)) as connection:
            sources = connection.execute('SELECT source_sha256 FROM shipped_listfile').fetchall()
            source = data / SOURCE
            if sources != [(sha256(source),)]:
                raise ValueError(f'Shipped listfile {index} was not built from {source}')
            if read_paths:
                return dict(connection.execute('SELECT lower_path, fdid FROM listfile_entries'))
    except sqlite3.Error as error:
        raise ValueError(f'Cannot read shipped listfile {index}: {error}') from error
