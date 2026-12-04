#!/usr/bin/env python3
"""Import the Forever 1.60.1.70938 atlas tables and set-1 textures from local CASC.

The active wowf build must be 1.60.1.70938. The DB2 layout hashes and the profession-sheet
member are pinned below so a later product build cannot silently reuse these table columns.
Run through scripts/agent/agent-run; no Blizzard CDN access is used. `--tables-only` exports
all four DB2 tables without changing textures.
"""

import argparse
import csv
import hashlib
import json
import os
import subprocess
import tempfile
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
ROOT = SCRIPT_DIR.parent
BUILD = "1.60.1.70938"
PRODUCT = "wowf"
INSTALL = Path(os.environ.get("WOW_INSTALL_PATH", "/syncthing/World of Warcraft"))
CASC_LOCAL = Path(
    os.environ.get(
        "CASC_LOCAL",
        "/home/osso/Projects/world-of-osso/asset-resolver/target/debug/casc-local",
    )
)
TABLES = {
    "UiTextureAtlas": {
        "fdid": 897470,
        "layout": 0x91378408,
        "fields": 6,
        "columns": ["ID", "FileDataID", "UiTextureAtlasSetID", "AtlasWidth", "AtlasHeight", "UiCanvasID"],
        "text_columns": frozenset(),
    },
    "UiTextureAtlasElement": {
        "fdid": 1989276,
        "layout": 0x7CCBD18F,
        "fields": 2,
        "columns": ["ID", "Name"],
        "text_columns": frozenset({0}),
    },
    "UiTextureAtlasMember": {
        "fdid": 897532,
        "layout": 0x75E12F73,
        "fields": 14,
        "columns": [
            "CommittedName",
            "ID",
            "UiTextureAtlasID",
            "Width",
            "Height",
            "CommittedLeft",
            "CommittedRight",
            "CommittedTop",
            "CommittedBottom",
            "UiTextureAtlasElementID",
            "OverrideWidth",
            "OverrideHeight",
            "CommittedFlags",
            "UiCanvasID",
        ],
        "text_columns": frozenset({0}),
        "relationship_column": 9,
    },
    "UiTextureAtlasElementSliceData": {
        "fdid": 5319042,
        "layout": 0x32F4C664,
        "fields": 7,
        "columns": [
            "ID",
            "UiTextureAtlasElementID",
            "Left",
            "Top",
            "Right",
            "Bottom",
            "SliceMode",
        ],
        "text_columns": frozenset(),
    },
}


def active_product_build() -> tuple[str, str]:
    path = INSTALL / ".build.info"
    if not path.is_file():
        raise FileNotFoundError(f"local WoW install has no {path}")
    lines = path.read_text().splitlines()
    headers = [field.split("!", 1)[0] for field in lines[0].split("|")]
    rows = [dict(zip(headers, line.split("|"))) for line in lines[1:]]
    active = [row for row in rows if row.get("Product") == PRODUCT and row.get("Active") == "1"]
    if len(active) != 1:
        raise RuntimeError(f"expected one active {PRODUCT} build in {path}, found {len(active)}")
    return active[0]["Version"], active[0]["Build Key"]


def extract_local_db2_tables(staging: Path) -> dict[str, Path]:
    if not CASC_LOCAL.is_file():
        raise FileNotFoundError(f"local CASC extractor not found: {CASC_LOCAL}")
    env = dict(os.environ, WOW_PRODUCT=PRODUCT, WOW_INSTALL_PATH=str(INSTALL))
    fdids = [str(table["fdid"]) for table in TABLES.values()]
    result = subprocess.run(
        [str(CASC_LOCAL), *fdids, "-o", str(staging)],
        cwd=ROOT,
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    files = {name: staging / f"{table['fdid']}.db2" for name, table in TABLES.items()}
    missing = [str(path) for path in files.values() if not path.is_file()]
    if result.returncode or missing:
        raise RuntimeError(
            f"local CASC DB2 extraction failed for {PRODUCT} {BUILD}: "
            f"exit={result.returncode}, missing={missing}, stderr={result.stderr.strip()}"
        )
    return files


def export_local_atlas_tables(db2_files: dict[str, Path], output: Path) -> dict[str, dict]:
    from server_db2 import db2_casc

    output.mkdir(parents=True, exist_ok=True)
    exported = {}
    available_keys = db2_casc.configured_key_census()
    for name, table in TABLES.items():
        relationship_column = table.get("relationship_column")
        db2_bytes = db2_files[name].read_bytes()
        header, records = db2_casc.decode(
            db2_bytes,
            text_columns=table["text_columns"],
            relationship_column=relationship_column,
            available_keys=available_keys,
        )
        if header["layout_hash"] != table["layout"] or header["field_count"] != table["fields"]:
            raise RuntimeError(
                f"{name} layout mismatch: got {header['layout_hash']:#010x}/"
                f"{header['field_count']} fields, expected {table['layout']:#010x}/"
                f"{table['fields']} fields"
            )
        csv_path = output / f"{name}.csv"
        with csv_path.open("w", newline="", encoding="utf-8") as stream:
            writer = csv.writer(stream, lineterminator="\n")
            writer.writerow(table["columns"])
            for _, values in sorted(records.items()):
                if name == "UiTextureAtlasElement":
                    values = [values[1], values[0]]
                else:
                    values = values[:len(table["columns"])]
                if len(values) != len(table["columns"]):
                    raise RuntimeError(f"{name} decoded a row with {len(values)} fields")
                writer.writerow(values)
        exported[name] = {
            "fdid": table["fdid"],
            "layout_hash": f"{header['layout_hash']:08x}",
            "records": len(records),
            "db2_sha256": hashlib.sha256(db2_bytes).hexdigest(),
            "csv_sha256": hashlib.sha256(csv_path.read_bytes()).hexdigest(),
        }
    validate_profession_sheet(output)
    return exported


def validate_profession_sheet(directory: Path) -> None:
    with (directory / "UiTextureAtlas.csv").open(newline="", encoding="utf-8") as stream:
        atlases = {int(row["ID"]): row for row in csv.DictReader(stream)}
    sheet = atlases.get(4058)
    expected_sheet = ("8164391", "1", "512", "128")
    if sheet is None or tuple(sheet[field] for field in ["FileDataID", "UiTextureAtlasSetID", "AtlasWidth", "AtlasHeight"]) != expected_sheet:
        raise RuntimeError(f"unexpected profession atlas 4058 source row: {sheet}")

    with (directory / "UiTextureAtlasMember.csv").open(newline="", encoding="utf-8") as stream:
        members = {int(row["ID"]): row for row in csv.DictReader(stream)}
    ring = members.get(39296)
    expected_ring = {
        "CommittedName": "profession-ring-frame-c60",
        "UiTextureAtlasID": "4058",
        "CommittedLeft": "94",
        "CommittedRight": "158",
        "CommittedTop": "51",
        "CommittedBottom": "115",
        "UiTextureAtlasElementID": "11419",
    }
    if ring is None or any(ring[key] != value for key, value in expected_ring.items()):
        raise RuntimeError(f"unexpected profession ring source row: {ring}")


def set_one_texture_ids(atlas_csv: Path) -> list[int]:
    with atlas_csv.open(newline="", encoding="utf-8") as stream:
        return sorted({
            int(row["FileDataID"])
            for row in csv.DictReader(stream)
            if row["UiTextureAtlasSetID"] == "1"
        })


def extract_local_textures(data: Path, staging: Path, fdids: list[int]) -> list[tuple[Path, Path]]:
    if not fdids:
        raise RuntimeError("Forever atlas build has no set-1 textures")
    if not CASC_LOCAL.is_file():
        raise FileNotFoundError(f"local CASC extractor not found: {CASC_LOCAL}")
    texture_staging = staging / "textures"
    texture_staging.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, WOW_PRODUCT=PRODUCT, WOW_INSTALL_PATH=str(INSTALL))
    result = subprocess.run(
        [str(CASC_LOCAL), *map(str, fdids), "-o", str(texture_staging)],
        cwd=ROOT,
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    extracted = []
    failed = []
    for fdid in fdids:
        matches = sorted(texture_staging.glob(f"{fdid}.*"))
        if not matches:
            failed.append(fdid)
            continue
        extracted.append((matches[0], data / "textures" / f"{fdid}.blp"))
    if result.returncode and not extracted:
        raise RuntimeError(f"local CASC texture extraction failed: {result.stderr.strip()}")
    if failed:
        raise RuntimeError(
            f"local CASC could not supply {len(failed)} set-1 textures for {PRODUCT} {BUILD}: "
            f"{failed}; stderr={result.stderr.strip()}"
        )
    return extracted


def publish_files(files: list[tuple[Path, Path]]) -> None:
    for source, destination in files:
        destination.parent.mkdir(parents=True, exist_ok=True)
        source.replace(destination)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data", type=Path, default=ROOT / "data")
    parser.add_argument(
        "--tables-only",
        action="store_true",
        help="export all four atlas tables without changing textures",
    )
    args = parser.parse_args()
    data = args.data.resolve()
    version, build_key = active_product_build()
    if version != BUILD:
        raise RuntimeError(f"active {PRODUCT} build is {version}, expected {BUILD}; refresh the pinned atlas source")

    data.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="forever-atlas-", dir=data) as temporary:
        staging = Path(temporary)
        raw_db2 = staging / "raw"
        raw_db2.mkdir()
        db2_files = extract_local_db2_tables(raw_db2)
        tables = staging / "tables"
        table_provenance = export_local_atlas_tables(db2_files, tables)
        texture_ids = set_one_texture_ids(tables / "UiTextureAtlas.csv")
        texture_files = (
            []
            if args.tables_only
            else extract_local_textures(data, staging, texture_ids)
        )
        db2_target = data / "db2" / BUILD
        staged_csvs = [(path, db2_target / path.name) for path in sorted(tables.glob("*.csv"))]
        provenance = {
            "product": PRODUCT,
            "build": version,
            "build_key": build_key,
            "source": "local CASC",
            "tables": table_provenance,
            "texture_export": {
                "mode": "skipped" if args.tables_only else "all set-one textures",
                "set_one_texture_count": len(texture_ids),
            },
        }
        provenance_path = tables / "provenance.json"
        provenance_path.write_text(json.dumps(provenance, indent=2) + "\n")
        staged_csvs.append((provenance_path, db2_target / "provenance.json"))
        publish_files(staged_csvs + texture_files)
    texture_status = (
        "textures unchanged (tables-only)"
        if args.tables_only
        else f"refreshed {len(texture_ids)} set-1 atlas textures"
    )
    print(f"Imported {len(TABLES)} local-CASC DB2 tables for {PRODUCT} {BUILD}; {texture_status}")


if __name__ == "__main__":
    main()
