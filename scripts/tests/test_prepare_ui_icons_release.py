import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from prepare_ui_icons import collect_required_icons, prepare_ui_icons  # noqa: E402
from db2_route_fixture import route_fixture_table, write_retail_csv_routes

BUILD = "12.1.5.70340"


def write_fixture(root: Path, exceptions: list[int]) -> None:
    db2 = root / "data/db2" / BUILD
    db2.mkdir(parents=True)
    (db2.parent / 'active').symlink_to(BUILD, target_is_directory=True)
    (db2 / "SpellMisc.csv").write_text("ID,SpellIconFileDataID,ActiveIconFileDataID\n1,101,0\n2,102,103\n")
    (db2 / "TraitDefinition.csv").write_text("ID,OverrideIcon\n1,0\n")
    (db2 / "ChrClasses.csv").write_text("ID,IconFileDataID\n1,0\n")
    (db2 / "ChrSpecialization.csv").write_text("ID,SpellIconFileID\n1,0\n")
    write_retail_csv_routes(root / 'data', db2, BUILD)
    textures = root / "data/textures"
    textures.mkdir(parents=True)
    (textures / "101.blp").write_bytes(b"BLP2" + b"\0" * 16)
    (root / "scripts").mkdir()
    (root / "scripts/ui-icon-exceptions.json").write_text(json.dumps({
        "version": 1,
        "spell_db2_build": BUILD,
        "exceptions": [{"fdid": fdid, "reason": "fixture: absent from local CASC"} for fdid in exceptions],
    }))
    # Extractor that finds nothing, like casc-local for root-absent FDIDs.
    extractor = root / "casc-local"
    extractor.write_text("#!/bin/sh\nexit 1\n")
    extractor.chmod(0o755)


class ReleaseIconExceptions(unittest.TestCase):
    def test_root_alias_requires_its_own_route_and_hash_before_selecting_icons(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write_fixture(root, exceptions=[])
            data = root / 'data'
            active = data / 'db2/active'
            alias = data / 'ItemAppearance.csv'
            content = 'ID,DefaultIconFileDataID\n77,12345\n'
            (active / alias.name).write_text(content)
            alias.write_text(content)
            write_retail_csv_routes(data, active, BUILD)
            with self.assertRaisesRegex(ValueError, 'no aliases route for ItemAppearance.csv'):
                collect_required_icons(data)

            route_fixture_table(data, alias, active / 'receipt.json', 'wow', 'aliases')
            manifest = collect_required_icons(data)
            icon = next(row for row in manifest['icons'] if row['fdid'] == 12345)
            self.assertIn('ItemAppearance.csv:DefaultIconFileDataID', icon['sources'])

            alias.write_text(content.replace('12345', '54321'))
            with self.assertRaisesRegex(ValueError, 'ItemAppearance.csv: SHA-256 differs'):
                collect_required_icons(data)

    def test_missing_icons_are_extracted_once_from_their_source_product(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write_fixture(root, exceptions=[])
            forever = root / "data/db2/1.60.1.70205/items"
            forever.mkdir(parents=True)
            (forever / "manifest.json").write_text(json.dumps({
                "product": "wow_classic_beta", "build": "1.60.1.70205",
            }))
            (forever / "Item.csv").write_text("ID,IconFileDataID\n271655,7813752\n2,102\n")
            (forever / "ItemAppearance.csv").write_text("ID,DefaultIconFileDataID\n130040,7813752\n")
            write_retail_csv_routes(root / 'data', forever, '1.60.1.70205', 'wow_classic_beta')
            (forever / 'receipt.json').rename(forever.parent / 'receipt.json')
            installed_forever = root / "data/db2/1.60.1.71139"
            installed_forever.mkdir()
            (installed_forever / "receipt.json").write_text(json.dumps({
                "identity": {"product": "wowf", "build": "1.60.1.71139"},
            }))
            (installed_forever / "Item.csv").write_text("ID,IconFileDataID\n271656,7813753\n")
            write_retail_csv_routes(root / 'data', installed_forever, '1.60.1.71139', 'wowf')
            extractor = root / "casc-local"
            extractor.write_text(f"#!{sys.executable}\n" + """\
import json, os, sys
from pathlib import Path
product = os.environ['WOW_PRODUCT']
fdids = sys.argv[1:-2]
with Path('requests.jsonl').open('a') as log:
    log.write(json.dumps([product, fdids]) + '\\n')
available = {'wow': {'102', '103'}, 'wow_classic_beta': {'7813752'}, 'wowf': {'7813753'}}[product]
for fdid in fdids:
    if fdid in available:
        (Path(sys.argv[-1]) / f'{fdid}.blp').write_bytes(b'BLP2' + bytes(16))
""")
            prepare_ui_icons(root, extractor)
            requests = [json.loads(line) for line in (root / "requests.jsonl").read_text().splitlines()]
            self.assertEqual(requests, [
                ["wow", ["102", "103"]],
                ["wow_classic_beta", ["7813752"]],
                ["wowf", ["7813753"]],
            ])
            self.assertTrue((root / "data/textures/7813752.blp").is_file())
            provenance = json.loads((root / "data/cache/ui-icon-provenance.json").read_text())
            self.assertEqual(provenance["status"], "complete")
            self.assertEqual(provenance["missing_fdids"], [])

    def test_listed_exceptions_ship_absent_and_are_recorded(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write_fixture(root, exceptions=[102, 103])
            manifest = prepare_ui_icons(root, root / "casc-local")
            self.assertEqual(manifest['spell_db2_build'], BUILD)
            self.assertEqual([icon["fdid"] for icon in manifest["icons"]], [101, 102, 103])
            provenance = json.loads((root / "data/cache/ui-icon-provenance.json").read_text())
            self.assertEqual(provenance["status"], "complete-with-exceptions")
            self.assertEqual(provenance["missing_fdids"], [102, 103])
            self.assertEqual([entry["fdid"] for entry in provenance["excepted"]], [102, 103])
            self.assertEqual([icon["fdid"] for icon in provenance["icons"]], [101])

    def test_unlisted_missing_icon_still_fails_release(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write_fixture(root, exceptions=[102])
            with self.assertRaisesRegex(ValueError, r"1 required icons absent/invalid without an exception.*\[103\]"):
                prepare_ui_icons(root, root / "casc-local")
            missing = json.loads((root / "data/diagnostics/ui-icon-preparation/missing.json").read_text())
            self.assertEqual(missing["fdids"], [103])


if __name__ == "__main__":
    unittest.main()
