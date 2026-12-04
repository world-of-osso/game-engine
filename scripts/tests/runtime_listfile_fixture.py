"""Create a small valid shipped-listfile pair for bundle and closure tests."""
from contextlib import closing
import hashlib
import sqlite3


def write_runtime_listfile(data, rows=((123, 'Interface/Proof.blp'),)):
    source = data / 'community-listfile.csv'
    source.write_text(''.join(f'{fdid};{path}\n' for fdid, path in rows))
    index = data / 'cache/runtime-listfile.sqlite'
    index.parent.mkdir(exist_ok=True)
    with closing(sqlite3.connect(index)) as connection, connection:
        connection.execute('CREATE TABLE shipped_listfile(source_sha256 TEXT NOT NULL)')
        connection.execute('INSERT INTO shipped_listfile VALUES (?)', (hashlib.sha256(source.read_bytes()).hexdigest(),))
        connection.execute('CREATE TABLE listfile_entries(fdid INTEGER PRIMARY KEY, path TEXT, lower_path TEXT UNIQUE)')
        connection.executemany('INSERT INTO listfile_entries VALUES (?,?,?)',
                               [(fdid, path, path.lower()) for fdid, path in rows])
        connection.execute('PRAGMA user_version = 1')
    (data / 'cache/runtime-listfile.sha256').write_text(hashlib.sha256(index.read_bytes()).hexdigest() + '\n')
    return index
