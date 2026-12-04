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
            if connection.execute('PRAGMA user_version').fetchone() != (1,):
                raise ValueError(f'Unsupported shipped listfile schema: {index}')
            select = 'SELECT fdid, lower_path FROM listfile_entries'
            if not read_paths:
                connection.execute(select + ' LIMIT 0')
                return None
            by_fdid, by_path = {}, {}
            for fdid, path in connection.execute(select):
                by_fdid[fdid] = path
                by_path[path] = fdid
            return by_fdid, by_path
    except sqlite3.Error as error:
        raise ValueError(f'Cannot read shipped listfile {index}: {error}') from error
