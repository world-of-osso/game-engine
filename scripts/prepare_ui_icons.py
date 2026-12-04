"""Developer/build asset preparation; never imported by the shipped client.

Enumerate all positive spell/trait icon metadata, not guessed learned builds, plus
source-local item icons and class/spec portraits. Runtime reads extracted BLP only.
"""
import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import subprocess

from db2_source import is_pinned_export, open_pinned_csv, open_csv, routed_csv_source
MANIFEST = Path("cache/required-ui-icons.json")
EXCEPTIONS = Path("scripts/ui-icon-exceptions.json")


def hash_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def icon_tables(data: Path) -> dict[Path, tuple[str, ...]]:
    directory = Path('db2/active')
    tables = {
        directory / "SpellMisc.csv": ("SpellIconFileDataID", "ActiveIconFileDataID"),
        directory / "TraitDefinition.csv": ("OverrideIcon",),
        directory / "ChrClasses.csv": ("IconFileDataID",),
        directory / "ChrSpecialization.csv": ("SpellIconFileID",),
    }
    for pattern, column in [
        ("db2/active/Item.csv", "IconFileDataID"),
        ("ItemAppearance.csv", "DefaultIconFileDataID"),
        ("db2/*/Item.csv", "IconFileDataID"),
        ("db2/*/ItemAppearance.csv", "DefaultIconFileDataID"),
        ("db2/*/items/Item.csv", "IconFileDataID"),
        ("db2/*/items/ItemAppearance.csv", "DefaultIconFileDataID"),
    ]:
        for path in data.glob(pattern):
            relative = path.relative_to(data)
            if relative.parts[0] == 'db2' and relative.parts[1] not in ('active', 'forever'):
                if not is_pinned_export(path) or (data / 'db2/active').resolve() in path.resolve().parents:
                    continue  # Never enumerate the active target a second time as historical.
            tables[relative] = (column,)
    return tables


def extraction_product(path: Path) -> str:
    # Owned item exports carry their own product in the item manifest. The
    # other explicitly versioned historical tables are Retail unless their receipt says otherwise.
    if path.parent.name == "items":
        metadata = json.loads((path.parent / "manifest.json").read_text())
    elif (path.parent / "receipt.json").is_file():
        metadata = json.loads((path.parent / "receipt.json").read_text())["identity"]
    else:
        return "wow"
    return metadata["product"]


def collect_required_icons(data: Path) -> dict:
    sources: dict[int, set[str]] = {}
    products: dict[int, str] = {}
    table_hashes = {}
    for relative, columns in sorted(icon_tables(data).items()):
        path = data / relative
        if is_pinned_export(path):
            product, digest = extraction_product(path), hash_file(path)
            opener = open_pinned_csv
        else:
            identity, digest = routed_csv_source(path)
            product = identity['product']
            opener = open_csv
        table_hashes[str(relative)] = digest
        with opener(path) as stream:
            reader = csv.DictReader(stream)
            absent = set(columns) - set(reader.fieldnames or [])
            if absent:
                raise ValueError(f"{path}: missing icon columns {sorted(absent)}")
            for row in reader:
                for column in columns:
                    fdid = int(row[column])
                    if fdid > 0:
                        sources.setdefault(fdid, set()).add(f"{relative}:{column}")
                        # The flat FDID cache retains Retail precedence for a
                        # shared icon; each missing FDID has one extraction owner.
                        if fdid not in products or product == "wow":
                            products[fdid] = product
    return {
        "version": 1,
        "spell_db2_build": routed_csv_source(data / 'db2/active/SpellMisc.csv')[0]['build'],
        "scope": "All positive SpellMisc/trait/class/spec icons and source-local item icons; superset of reachable spellbook/talent icons.",
        "source_tables": table_hashes,
        "icons": [
            {"fdid": fdid, "product": products[fdid], "sources": sorted(origin)}
            for fdid, origin in sorted(sources.items())
        ],
    }


def missing_required_icons(manifest: dict, data: Path) -> list[int]:
    missing = []
    for entry in manifest["icons"]:
        fdid = entry["fdid"]
        path = data / "textures" / f"{fdid}.blp"
        if not path.is_file():
            missing.append(fdid)
            continue
        with path.open("rb") as source:
            if source.read(4) not in (b"BLP1", b"BLP2"):
                missing.append(fdid)
    return missing


def write_json_if_changed(path: Path, value: dict) -> None:
    encoded = json.dumps(value, indent=2) + "\n"
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.is_file() or path.read_text() != encoded:
        path.write_text(encoded)


def normalize_extracted_icon_names(data: Path, fdids: list[int]) -> None:
    # casc-local uses .dat when the local listfile has no name. FDID and BLP header
    # still identify the same authentic bytes; normalize their cache filename only.
    for fdid in fdids:
        source = data / "textures" / f"{fdid}.dat"
        destination = data / "textures" / f"{fdid}.blp"
        if source.is_file() and not destination.exists():
            with source.open("rb") as stream:
                is_blp = stream.read(4) in (b"BLP1", b"BLP2")
            if is_blp:
                source.rename(destination)


def load_icon_exceptions(root: Path) -> dict[int, str]:
    """User-approved (2026-10-11) icons unobtainable from local CASC; each needs a concrete reason."""
    document = json.loads((root / EXCEPTIONS).read_text())
    return {entry["fdid"]: entry["reason"] for entry in document["exceptions"]}


def record_icon_provenance(data: Path, manifest: dict, missing: list[int], excepted: dict[int, str]) -> None:
    absent = set(missing)
    records = []
    for entry in manifest["icons"]:
        fdid = entry["fdid"]
        if fdid not in absent:
            path = data / "textures" / f"{fdid}.blp"
            records.append({"fdid": fdid, "sha256": hash_file(path), "bytes": path.stat().st_size})
    write_json_if_changed(data / "cache/ui-icon-provenance.json", {
        "status": "incomplete" if absent - set(excepted) else "complete-with-exceptions" if missing else "complete",
        "missing_fdids": missing,
        "excepted": [{"fdid": fdid, "reason": excepted[fdid]} for fdid in missing if fdid in excepted],
        "extractor": "casc-local (local WoW archives only; developer build step)",
        "source_tables": manifest["source_tables"],
        "icons": records,
    })


def extract_missing_icons(root: Path, extractor: Path, manifest: dict, missing: list[int], evidence: Path) -> int:
    if not extractor.is_file():
        raise ValueError(f"UI icon pre-extraction needs {extractor}; {len(missing)} required FDIDs absent: {missing[:32]}")
    absent = set(missing)
    by_product: dict[str, list[int]] = {}
    for icon in manifest["icons"]:
        if icon["fdid"] in absent:
            by_product.setdefault(icon["product"], []).append(icon["fdid"])
    status = 0
    with (evidence / "extract.log").open("a") as log:
        for product, fdids in sorted(by_product.items()):
            log.write(f"\nPreparing {len(fdids)} declared UI icon FDIDs from local CASC product {product}\n")
            log.flush()
            result = subprocess.run([str(extractor), *map(str, fdids), "-o", str(root / "data/textures")],
                                    cwd=root, env=dict(os.environ, WOW_PRODUCT=product),
                                    stdout=log, stderr=subprocess.STDOUT)
            if result.returncode:
                status = result.returncode
    normalize_extracted_icon_names(root / "data", missing)
    return status


def prepare_ui_icons(root: Path, extractor: Path) -> dict:
    data = root / "data"
    excepted = load_icon_exceptions(root)
    manifest = collect_required_icons(data)
    write_json_if_changed(data / MANIFEST, manifest)
    missing = missing_required_icons(manifest, data)
    record_icon_provenance(data, manifest, missing, excepted)
    evidence = data / "diagnostics/ui-icon-preparation"
    evidence.mkdir(parents=True, exist_ok=True)
    if missing:
        # Always retry extraction, including excepted icons, so a newly recoverable icon ships.
        status = extract_missing_icons(root, extractor, manifest, missing, evidence)
        missing = missing_required_icons(manifest, data)
        record_icon_provenance(data, manifest, missing, excepted)
        unexcepted = [fdid for fdid in missing if fdid not in excepted]
        if unexcepted:
            write_json_if_changed(evidence / "missing.json", {"fdids": unexcepted, "extract_exit": status})
            raise ValueError(f"UI asset preparation failed: {len(unexcepted)} required icons absent/invalid without an exception in {EXCEPTIONS}: {unexcepted[:32]}; complete list/log: {evidence}")
    (evidence / "missing.json").unlink(missing_ok=True)
    shipped_missing = f"; {len(missing)} listed exceptions ship absent" if missing else ""
    print(f"Prepared {len(manifest['icons']) - len(missing)} required UI icon BLPs{shipped_missing}; manifest/provenance ship in data/cache/", flush=True)
    return manifest


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--extractor", type=Path)
    args = parser.parse_args()
    root = args.root.resolve()
    extractor = args.extractor or root.parent / "asset-resolver/target/debug/casc-local"
    try:
        prepare_ui_icons(root, extractor)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
