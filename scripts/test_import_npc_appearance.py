"""Behavioral fixtures for the bounded local NPC importer (stdlib only)."""

import importlib.util
import contextlib
import io
import gc
import warnings
import json
import sqlite3
import struct
import tempfile
import unittest
from pathlib import Path

from scripts.tests.db2_route_fixture import write_retail_csv_routes

SCRIPT = Path(__file__).with_name("import_npc_appearance.py")


def load_importer():
    if not SCRIPT.exists():
        return None
    spec = importlib.util.spec_from_file_location("npc_importer", SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def fixture(layout=0x4D9FE25C, related=False, copies=(), encrypted=False):
    """Two concrete records, palette lookup, common override, signed packing."""
    if related:
        fields = [(0, 8, 0, 0, 0, 0, 0), (8, 8, 0, 1, 8, 8, 0)]
        records = bytes([3, 9, 4, 10])
        palette = common = b""
        ids = struct.pack("<2I", 101, 102)
        relations = struct.pack("<7I", 2, 17, 18, 17, 0, 18, 1)
        size, flags = 2, 4
    else:
        fields = [
            (0, 16, 0, 5, 0, 16, 0),
            (16, 1, 8, 3, 16, 1, 0),
            (17, 2, 0, 5, 17, 2, 0),
            (19, 4, 0, 1, 19, 4, 0),
            (23, 0, 8, 2, 7, 0, 0),
            (23, 16, 0, 5, 23, 16, 0),
            (39, 16, 0, 5, 39, 16, 0),
        ]
        records = b"".join(
            (rid | race << 16 | sex << 17 | 2 << 19 | 31 << 23 | 32 << 39).to_bytes(
                7, "little"
            )
            for rid, race, sex in [(17, 0, 0), (18, 1, 3)]
        )
        palette = struct.pack("<2I", 1, 4)
        common = struct.pack("<2I", 18, 42)
        ids = relations = b""
        size, flags = 7, 0
    n = len(fields)
    start = 204 + 40 + n * 4 + n * 24 + len(palette) + len(common)
    header = bytearray(204)
    header[:4] = b"WDC5"
    struct.pack_into("<I", header, 4, 5)
    struct.pack_into("<9I", header, 136, 2, n, size, 0, 0, layout, 17, 102, 0)
    struct.pack_into(
        "<HH7I",
        header,
        172,
        flags,
        0,
        n,
        0,
        int(related),
        n * 24,
        len(common),
        len(palette),
        1,
    )
    section = struct.pack(
        "<Q8I", int(encrypted), start, 2, 0, 0, len(ids), len(relations), 0, len(copies)
    )
    return (
        bytes(header)
        + section
        + bytes(n * 4)
        + b"".join(struct.pack("<HH5I", *f) for f in fields)
        + palette
        + common
        + records
        + ids
        + b"".join(struct.pack("<2I", *pair) for pair in copies)
        + relations
    )


class ImportTests(unittest.TestCase):
    def setUp(self):
        self.m = load_importer()
        self.assertIsNotNone(self.m, "NPC importer not implemented")

    def test_database_helpers_close_connections_without_resource_warnings(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "closed.sqlite"
            with warnings.catch_warnings(record=True) as observed:
                warnings.simplefilter("always", ResourceWarning)
                self.m.write_database(path, ([], [], [], [(42, 0)]))
                self.assertEqual(
                    self.m.read_sqlite(path, "SELECT display_id FROM display_coverage"),
                    [(42,)],
                )
                gc.collect()
            self.assertEqual(
                [
                    str(item.message)
                    for item in observed
                    if item.category is ResourceWarning
                ],
                [],
            )

    def test_inline_palette_common_signed_and_copy(self):
        rows = self.m.read_wdc5(fixture(copies=[(19, 18)]), "extra")
        self.assertEqual(
            rows,
            {
                17: ((17, 1, 0, 2, 7, 31, 32), None),
                18: ((18, 4, -1, 2, 42, 31, 32), None),
                19: ((19, 4, -1, 2, 7, 31, 32), None),
            },
        )

    def test_noninline_relations_and_copy(self):
        for kind, layout in [("option", 0x2F331C33), ("geoset", 0x5E539080)]:
            with self.subTest(kind=kind):
                self.assertEqual(
                    self.m.read_wdc5(fixture(layout, True, [(103, 101)]), kind),
                    {101: ((3, 9), 17), 102: ((4, 10), 18), 103: ((3, 9), 17)},
                )

    def test_decrypted_keyed_section_is_read(self):
        self.assertEqual(len(self.m.read_wdc5(fixture(encrypted=True), "extra",
                                             available_keys={"0000000000000001"})), 2)
        with self.assertRaisesRegex(ValueError, "requires an explicit key census"):
            self.m.read_wdc5(fixture(encrypted=True), "extra")

    def test_rejects_unsupported_or_corrupt_inputs(self):
        cases = []
        b = bytearray(fixture())
        struct.pack_into("<I", b, 156, 1)
        cases.append((b, "layout"))
        b = bytearray(fixture())
        struct.pack_into("<I", b, 204 + 40 + 28 + 8, 4)
        cases.append((b, "storage"))
        b = bytearray(fixture())
        struct.pack_into("<H", b, 172, 1)
        cases.append((b, "flags"))
        b = bytearray(fixture(encrypted=True))
        b[-14:] = bytes(14)
        cases.append((b, "encrypted"))
        cases.append((fixture()[:-1], "truncated"))
        cases.append((fixture(copies=[(20, 999)]), "copy"))
        for data, message in cases:
            with (
                self.subTest(message=message),
                self.assertRaisesRegex(ValueError, message),
            ):
                self.m.read_wdc5(data, "extra", available_keys=set())

    def test_join_selects_authored_hd_sd_and_preserves_regular(self):
        displays = {13035: 17, 13036: 17, 130617: 18, 99: 0}
        extra = {
            17: ((17, 1, 0, 2, 0, 31, 32), None),
            18: ((18, 4, 1, 3, 0, 33, 34), None),
        }
        options = {1: ((10, 100), 17), 2: ((11, 101), 17), 3: ((12, 102), 18)}
        geosets = {1: ((3, 2), 13035), 2: ((4, 1), 130617), 3: ((1, 1), 99)}
        paths = {
            13035: "character/human/male/humanmale_hd.m2",
            13036: "character/human/male/humanmale.m2",
            130617: "character/nightelf/female/nightelffemale_hd.m2",
        }
        result = self.m.join_appearances(
            displays, extra, options, geosets, paths, {31: 501, 32: 502, 34: 504}
        )
        self.assertEqual(
            result,
            (
                [(13035, 1, 0, 2, 502), (13036, 1, 0, 2, 501), (130617, 4, 1, 3, 504)],
                [(13035, 100), (13035, 101), (13036, 100), (13036, 101), (130617, 102)],
                [(99, 1, 1), (13035, 3, 2), (130617, 4, 1)],
                [(99, 0), (13035, 1), (13036, 1), (130617, 1)],
            ),
        )
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "appearance.sqlite"
            self.m.write_database(out, result)
            first = out.read_bytes()
            with contextlib.closing(sqlite3.connect(out)) as conn, conn:
                self.assertEqual(
                    conn.execute(
                        "select * from appearances order by display_id"
                    ).fetchall(),
                    result[0],
                )
                self.assertEqual(
                    conn.execute(
                        "select * from choices order by display_id, choice_id"
                    ).fetchall(),
                    result[1],
                )
                self.assertEqual(
                    conn.execute(
                        "select * from geosets order by display_id, geoset_index"
                    ).fetchall(),
                    result[2],
                )
                self.assertEqual(
                    conn.execute(
                        "select * from display_coverage order by display_id"
                    ).fetchall(),
                    result[3],
                )
            out.unlink()
            self.m.write_database(out, result)
            self.assertEqual(out.read_bytes(), first)
            with self.assertRaisesRegex(ValueError, "exists"):
                self.m.write_database(out, result)

    def test_cli_imports_local_files_and_reports_rows(self):
        self.assertTrue(hasattr(self.m, "main"), "CLI importer not implemented")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for filename, data in [
                ("1264997.db2", fixture()),
                ("3692043.db2", fixture(0x2F331C33, True)),
                ("1720141.db2", fixture(0x5E539080, True)),
            ]:
                (root / filename).write_bytes(data)
            active = root / 'db2/active'
            active.mkdir(parents=True)
            (active / "CreatureDisplayInfo.csv").write_text(
                "ID,ExtendedDisplayInfoID\n17,17\n18,0\n19,0\n"
            )
            (root / "community-listfile.csv").write_text(
                "100;character/human/male/humanmale_hd.m2\n"
            )
            (active / "TextureFileData.csv").write_text(
                "FileDataID,UsageType,MaterialResourcesID\n500,0,31\n501,0,32\n"
            )
            write_retail_csv_routes(root)
            with (
                contextlib.closing(sqlite3.connect(root / "models.sqlite")) as conn,
                conn,
            ):
                conn.execute(
                    "create table creature_displays (display_id integer, model_fdid integer)"
                )
                conn.execute("insert into creature_displays values (17, 100)")
            args = [
                "--db2-dir",
                str(root),
                "--data-dir",
                str(root),
                "--model-cache",
                str(root / "models.sqlite"),
                "--display-id",
                "17",
                "--display-id",
                "18",
                "--output",
                str(root / "result.sqlite"),
            ]
            # A loose projection and matching active receipt cannot replace a missing route.
            (root / 'CreatureDisplayInfo.csv').write_bytes((active / 'CreatureDisplayInfo.csv').read_bytes())
            index = active / 'receipt-routes.json'
            saved = index.read_text()
            document = json.loads(saved)
            del document['tables']['CreatureDisplayInfo.csv']
            index.write_text(json.dumps(document))
            with contextlib.redirect_stderr(io.StringIO()) as errors:
                self.assertEqual(self.m.main(args), 1)
            self.assertIn('no tables route for CreatureDisplayInfo.csv', errors.getvalue())
            self.assertFalse((root / 'result.sqlite').exists())
            index.write_text(saved)
            (root / 'CreatureDisplayInfo.csv').write_text('ID,ExtendedDisplayInfoID\n17,0\n')
            (root / 'TextureFileData.csv').write_text('FileDataID,UsageType,MaterialResourcesID\n999,0,32\n')
            output = io.StringIO()
            with contextlib.redirect_stdout(output):
                self.assertEqual(self.m.main(args), 0)
            report = json.loads(output.getvalue())
            self.assertEqual(
                report["counts"],
                {"appearances": 1, "choices": 1, "geosets": 2, "display_coverage": 2},
            )
            with (
                contextlib.closing(sqlite3.connect(root / "result.sqlite")) as conn,
                conn,
            ):
                self.assertEqual(
                    conn.execute("select * from appearances").fetchall(),
                    [(17, 1, 0, 2, 501)],
                )
                self.assertEqual(
                    conn.execute("select * from choices").fetchall(), [(17, 9)]
                )
                self.assertEqual(
                    conn.execute(
                        "select * from display_coverage order by display_id"
                    ).fetchall(),
                    [(17, 1), (18, 0)],
                )
                self.assertIsNone(
                    conn.execute(
                        "select requires_appearance from display_coverage where display_id=19"
                    ).fetchone()
                )
            with (
                contextlib.closing(sqlite3.connect(root / "outfits.sqlite")) as conn,
                conn,
            ):
                conn.execute(
                    "create table material_to_texture (material_resource_id integer, texture_fdid integer)"
                )
                conn.execute("insert into material_to_texture values (32, 501)")
            args[-1] = str(root / "cached.sqlite")
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(
                    self.m.main(
                        args + ["--outfit-cache", str(root / "outfits.sqlite")]
                    ),
                    0,
                )
            self.assertEqual(
                (root / "result.sqlite").read_bytes(),
                (root / "cached.sqlite").read_bytes(),
            )
            (active / "TextureFileData.csv").write_text(
                "FileDataID,UsageType,MaterialResourcesID\n501,0,32\n502,0,32\n"
            )
            args[-1] = str(root / 'bad-digest.sqlite')
            with contextlib.redirect_stderr(io.StringIO()) as errors:
                self.assertEqual(self.m.main(args), 1)
            self.assertIn('SHA-256 differs', errors.getvalue())
            self.assertFalse((root / 'bad-digest.sqlite').exists())
            write_retail_csv_routes(root)
            args[-1] = str(root / "failed.sqlite")
            with contextlib.redirect_stderr(io.StringIO()) as errors:
                self.assertEqual(self.m.main(args), 1)
            self.assertIn("ambiguous material", errors.getvalue())
            self.assertFalse((root / "failed.sqlite").exists())

    def test_world_spawns_select_every_model_variant_and_explicit_override(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name, raw in [
                ("1264997.db2", fixture()),
                ("3692043.db2", fixture(layout=0x2F331C33, related=True)),
                ("1720141.db2", fixture(layout=0x5E539080, related=True)),
            ]:
                (root / name).write_bytes(raw)
            forms_path = root / "db2/active/SpellShapeshiftForm.csv"
            forms_path.parent.mkdir(parents=True)
            (forms_path.parent / "CreatureDisplayInfo.csv").write_text(
                "ID,ExtendedDisplayInfoID\n"
                "22132,0\n4203,0\n13031,0\n21774,0\n115607,0\n55287,0\n"
            )
            forms_path.write_text(
                "ID,Name_lang,CreatureDisplayID\n"
                "31,Moonkin Form,115607\n"
                "16,Ghost Wolf,55287\n"
                "99,No Display,0\n"
            )
            (forms_path.parent / "TextureFileData.csv").write_text(
                "FileDataID,UsageType,MaterialResourcesID\n"
            )
            write_retail_csv_routes(root)
            (root / "community-listfile.csv").write_text("")
            with contextlib.closing(sqlite3.connect(root / "models.sqlite")) as db:
                db.execute("CREATE TABLE creature_displays(display_id, model_fdid)")
            world = root / "world.sqlite"
            with contextlib.closing(sqlite3.connect(world)) as db, db:
                db.executescript("""
                    CREATE TABLE content_creature(guid,id1,id2,id3,map,modelid);
                    CREATE TABLE content_creature_template_model(CreatureID,Idx,CreatureDisplayID);
                    INSERT INTO content_creature VALUES(1,3674,12118,0,43,0);
                    INSERT INTO content_creature VALUES(2,3674,0,0,409,13031);
                    INSERT INTO content_creature_template_model VALUES(3674,0,4203);
                    INSERT INTO content_creature_template_model VALUES(3674,1,22132);
                    INSERT INTO content_creature_template_model VALUES(12118,0,13031);
                    INSERT INTO content_creature_template_model VALUES(17302,0,21774);
                """)
            before = world.read_bytes()
            output = root / "result.sqlite"
            argv = [
                "--db2-dir", str(root),
                "--data-dir", str(root),
                "--model-cache", str(root / "models.sqlite"),
                "--world-db", str(world),
                "--output", str(output),
            ]
            report_output = io.StringIO()
            with (
                contextlib.redirect_stdout(report_output),
                contextlib.redirect_stderr(io.StringIO()),
            ):
                try:
                    result = self.m.main(argv)
                except SystemExit as error:
                    result = error.code
            self.assertEqual(result, 0, "world-reference import must succeed")
            self.assertEqual(world.read_bytes(), before, "world DB must remain read-only")
            report = json.loads(report_output.getvalue())
            self.assertEqual(report["world_reference_count"], 3)
            self.assertEqual(report["shapeshift_form_display_count"], 2)
            self.assertEqual(report["shapeshift_form_displays_absent_from_source"], [])
            self.assertEqual(
                self.m.read_sqlite(
                    output, "SELECT * FROM display_coverage ORDER BY display_id"
                ),
                [(4203, 0), (13031, 0), (22132, 0), (55287, 0), (115607, 0)],
            )

    def test_zero_selected_hd_material_preserves_absence_without_sd_fallback(self):
        rows = self.m.join_appearances(
            {7: 17},
            {17: ((17, 1, 0, 2, 0, 31, 0), None)},
            {},
            {},
            {7: "character/human/male/humanmale_hd.m2"},
            {31: 501},
        )
        self.assertEqual(rows[0], [(7, 1, 0, 2, 0)])
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "appearance.sqlite"
            self.m.write_database(out, rows)
            with contextlib.closing(sqlite3.connect(out)) as conn:
                self.assertEqual(
                    conn.execute(
                        "SELECT baked_texture_fdid FROM appearances WHERE display_id = 7"
                    ).fetchone(),
                    (0,),
                )

    def test_nonzero_selected_hd_material_still_requires_texture_mapping(self):
        with self.assertRaisesRegex(ValueError, "display 7: unresolved material 32"):
            self.m.join_appearances(
                {7: 17},
                {17: ((17, 1, 0, 2, 0, 31, 32), None)},
                {},
                {},
                {7: "character/human/male/humanmale_hd.m2"},
                {31: 501},
            )

    def test_standalone_join_requires_path_even_for_hd_only_extra(self):
        extras = {17: ((17, 1, 0, 2, 0, 0, 32), None)}
        with self.assertRaisesRegex(ValueError, "display 7: missing model path"):
            self.m.join_appearances({7: 17}, extras, {}, {}, {}, {32: 501})

    def test_missing_extra_model_material_fail(self):
        extra = {17: ((17, 1, 0, 2, 0, 31, 32), None)}
        for extras, paths, textures, error in [
            ({}, {}, {}, "Extra"),
            (extra, {}, {}, "model"),
            (extra, {7: "humanmale_hd.m2"}, {31: 10}, "material"),
        ]:
            with self.subTest(error=error), self.assertRaisesRegex(ValueError, error):
                self.m.join_appearances({7: 17}, extras, {}, {}, paths, textures)


ACTIVE_DB2 = Path(__file__).resolve().parents[1] / "data/db2/active"


@unittest.skipUnless(
    (ACTIVE_DB2 / "SpellShapeshiftForm.csv").is_file(),
    "local active DB2 form data not present",
)
class LocalFormDisplayCoverageTests(unittest.TestCase):
    def test_world_import_covers_every_shapeshift_form_display(self):
        importer = load_importer()
        # Use the installed export as a pinned comparison. The importer below
        # reads a separate private active catalog with a receipt route.
        form_path = (ACTIVE_DB2 / "SpellShapeshiftForm.csv").resolve()
        displays_path = (ACTIVE_DB2 / "CreatureDisplayInfo.csv").resolve()
        form_displays = importer.referenced_shapeshift_displays(form_path)
        display_info = {
            int(row["ID"]): int(row["ExtendedDisplayInfoID"])
            for row in importer.read_csv(displays_path)
        }
        self.assertTrue(form_displays)
        self.assertTrue(form_displays <= display_info.keys())
        self.assertEqual(
            {display_info[display] for display in form_displays},
            {0},
            "update this fixture if a form display needs authored appearance rows",
        )

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name, raw in [
                ("1264997.db2", fixture()),
                ("3692043.db2", fixture(0x2F331C33, True)),
                ("1720141.db2", fixture(0x5E539080, True)),
            ]:
                (root / name).write_bytes(raw)
            forms_path = root / "db2/active/SpellShapeshiftForm.csv"
            forms_path.parent.mkdir(parents=True)
            with (forms_path.parent / "CreatureDisplayInfo.csv").open("w") as output:
                output.write("ID,ExtendedDisplayInfoID\n")
                for display in sorted(form_displays):
                    output.write(f"{display},0\n")
            forms_path.write_bytes(form_path.read_bytes())
            (forms_path.parent / "TextureFileData.csv").write_text(
                "FileDataID,UsageType,MaterialResourcesID\n"
            )
            write_retail_csv_routes(root)
            (root / "community-listfile.csv").write_text("")
            with contextlib.closing(sqlite3.connect(root / "models.sqlite")) as db:
                db.execute("CREATE TABLE creature_displays(display_id, model_fdid)")
            world = root / "world.sqlite"
            with contextlib.closing(sqlite3.connect(world)) as db, db:
                db.executescript(
                    """
                    CREATE TABLE content_creature(guid,id1,id2,id3,map,modelid);
                    CREATE TABLE content_creature_template_model(CreatureID,Idx,CreatureDisplayID);
                    """
                )
            output = root / "appearance.sqlite"
            report_output = io.StringIO()
            argv = [
                "--db2-dir", str(root),
                "--data-dir", str(root),
                "--model-cache", str(root / "models.sqlite"),
                "--world-db", str(world),
                "--output", str(output),
            ]
            with contextlib.redirect_stdout(report_output):
                self.assertEqual(importer.main(argv), 0)
            report = json.loads(report_output.getvalue())
            self.assertEqual(report["shapeshift_form_display_count"], len(form_displays))
            self.assertEqual(report["shapeshift_form_displays_absent_from_source"], [])
            coverage = importer.read_sqlite(
                output,
                "SELECT display_id, requires_appearance FROM display_coverage "
                "ORDER BY display_id",
            )
            self.assertEqual(
                coverage,
                [(display, 0) for display in sorted(form_displays)],
            )


RETAIL_DATA = Path("/syncthing/Sync/Projects/world-of-osso/game-engine/data")
RETAIL_INPUTS = RETAIL_DATA / "diagnostics/npc-appearance-retail-20260926"


@unittest.skipUnless(
    (RETAIL_INPUTS / "csv/TextureFileData.csv").exists(),
    "local build 69933 Retail importer inputs not present",
)
class RetailLocalDataTests(unittest.TestCase):
    """Build 69933 local-CASC inputs: enUS TextureFileData and Retail-only displays."""

    @classmethod
    def setUpClass(cls):
        cls.m = load_importer()
        cls.tmp = tempfile.TemporaryDirectory()
        out = Path(cls.tmp.name) / "retail.sqlite"
        pinned = out.parent / 'db2/12.1.0.69933'
        pinned.mkdir(parents=True)
        for name in ('CreatureDisplayInfo.csv', 'TextureFileData.csv'):
            (pinned / name).write_bytes((RETAIL_INPUTS / 'csv' / name).read_bytes())
        write_retail_csv_routes(out.parent, pinned, pinned.name)
        args = [
            "--db2-dir", str(RETAIL_INPUTS / "importdb2"),
            "--data-dir", str(RETAIL_INPUTS / "csv"),
            '--historical-csv-dir', str(pinned),
            "--model-cache",
            str(RETAIL_DATA / "cache/creature_display-retail-20260926.sqlite"),
            "--output", str(out),
        ]
        for display in (85531, 145153, 1436, 4907):
            args += ["--display-id", str(display)]
        with contextlib.redirect_stdout(io.StringIO()):
            cls.status = cls.m.main(args)
        with contextlib.closing(sqlite3.connect(out)) as conn:
            cls.appearances = {
                row[0]: row[1:] for row in conn.execute("SELECT * FROM appearances")
            }
            cls.coverage = dict(conn.execute("SELECT * FROM display_coverage"))

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_nightborne_display_85531_imports_its_material_444164_texture(self):
        self.assertEqual(self.status, 0)
        self.assertEqual(self.appearances[85531], (27, 0, 0, 1984904))

    def test_retail_only_tauren_display_imports_hd_bake(self):
        # Tahu Sagewind (145153) exists only in the build 69933 CreatureDisplayInfo.
        self.assertEqual(self.appearances[145153], (6, 0, 0, 7954180))

    def test_existing_and_ordinary_displays_keep_their_rows(self):
        self.assertEqual(self.appearances[1436], (1, 0, 0, 1051479))
        self.assertEqual(self.coverage[4907], 0)
        self.assertNotIn(4907, self.appearances)


if __name__ == "__main__":
    unittest.main()
