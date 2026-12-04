"""Full-catalog roots use real fixture bytes and catalogs, not a census."""

import importlib.util
from pathlib import Path
import sqlite3
import struct
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).parents[1]))
from asset_closure import RawByteGraph
from closure_seeds import seed_terrain, seed_catalogs


def chunk(tag, payload):
    return tag[::-1].encode() + struct.pack("<I", len(payload)) + payload


class FullRootsTests(unittest.TestCase):
    def test_wdt_only_map_reaches_its_authored_tile_without_named_root(self):
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            (data / "terrain").mkdir()
            maid = struct.pack("<8I", 20, 0, 0, 0, 0, 21, 0, 0)
            (data / "terrain/10.wdt").write_bytes(chunk("MAID", maid))
            (data / "terrain/20.adt").write_bytes(chunk("MVER", struct.pack("<I", 18)))
            graph = RawByteGraph(
                data, {10: "world/maps/newmap/newmap.wdt"}, "wow", "fixture"
            )
            seed_terrain(
                graph, {"maps": [{"id": 1, "directory": "newmap", "tiles": "all"}]}
            )
            result = graph.run()
            self.assertEqual(
                [(a["fdid"], a["type"]) for a in result["assets"]],
                [(10, "wdt"), (20, "adt"), (21, "blp")],
            )
            self.assertEqual(result["summary"]["present"], 2)
            self.assertEqual(result["summary"]["missing"], 1)

    def test_selected_wdt_uses_maid_ids_and_only_active_selected_tiles(self):
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            (data / "terrain").mkdir()
            main = struct.pack("<6I", 1, 0, 1, 0, 0, 0)
            maid = struct.pack(
                "<24I", 20, 21, 22, 23, 24, 25, 26, 27,
                30, 0, 0, 0, 0, 0, 0, 0,
                40, 0, 0, 0, 0, 0, 0, 0,
            )
            (data / "terrain/10.wdt").write_bytes(
                chunk("MAIN", main) + chunk("MAID", maid)
            )
            paths = {99: "world/maps/fixture/fixture_0_0.adt"}
            graph = RawByteGraph(data, paths, "wow", "fixture")
            seed_terrain(graph, {"maps": [{
                "id": 1, "directory": "fixture", "tiles": [[0, 0], [2, 0]],
                "wdt_fdid": 10,
            }]})
            result = graph.run()
            self.assertEqual(
                {row["fdid"] for row in result["assets"]}, {10, *range(20, 28)}
            )
            self.assertTrue(any(
                row["code"] == "inactive_wdt_tile" and "2,0" in row["reason"]
                for row in result["unresolved"]
            ))
            self.assertTrue(all(
                any(edge["parent_fdid"] == 10 for edge in row["edges"])
                for row in result["assets"] if row["fdid"] != 10
            ))

    def test_wdt_global_wmo_is_a_required_dependency(self):
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            (data / "terrain").mkdir()
            placement = bytes(64)
            (data / "terrain/10.wdt").write_bytes(
                chunk("MWMO", b"world/global.wmo\0") + chunk("MODF", placement)
            )
            graph = RawByteGraph(
                data,
                {10: "world/maps/indoor/indoor.wdt", 11: "world/global.wmo"},
                "wow",
                "fixture",
            )
            graph.add(10, "wdt", "global WMO map")
            result = graph.run()
            self.assertEqual(
                [(a["fdid"], a["type"]) for a in result["assets"]],
                [(10, "wdt"), (11, "wmo")],
            )

    def test_full_npcs_include_spawns_outside_named_tiles(self):
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            db = sqlite3.connect(data / "world.db")
            db.executescript("""
                CREATE TABLE content_creature(guid,id1,id2,id3,modelid,position_x,position_y,map);
                INSERT INTO content_creature VALUES(7,3,0,0,90,100,200,999);
                CREATE TABLE content_creature_template_model(CreatureID,CreatureDisplayID,Idx);
                INSERT INTO content_creature_template_model VALUES(3,91,0);
                CREATE TABLE content_gameobject(guid,id,map,position_x,position_y);
                CREATE TABLE content_gameobject_template(entry,type,displayId);
                CREATE TABLE content_item(ID,DisplayInfoID);
                CREATE TABLE spell_name(ID);
            """)
            db.commit()
            db.close()
            graph = RawByteGraph(data, {}, "wow", "fixture")
            seed_catalogs(
                graph,
                data / "world.db",
                {
                    "maps": "all",
                    "characters": "all",
                    "npc_displays": "all",
                    "game_objects": "all",
                    "items": "all",
                    "spells": "all",
                },
            )
            self.assertEqual(graph.seeds["world_selection"]["displays"], [90, 91])
            self.assertEqual(
                [r["guid"] for r in graph.seeds["world_selection"]["spawns"]], [7]
            )


if __name__ == "__main__":
    unittest.main()
