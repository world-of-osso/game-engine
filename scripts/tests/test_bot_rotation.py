"""Generic rule, exercised against retained actual installed DB2 rows."""
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from db2_route_fixture import temporary_retail_csv_fixture
import bot_rotation

DATA = Path(__file__).parent / "fixtures/bot_harness/db2"


class BotRotationTests(unittest.TestCase):
    def setUp(self):
        self.db2 = temporary_retail_csv_fixture(DATA, self.addCleanup)

    def test_native_authored_order_is_preserved(self):
        snapshot = json.loads((DATA.parent / "assisted-native.json").read_text())
        self.assertEqual(bot_rotation.authored_next(snapshot), 35395)
        snapshot["failure_reason"] = "Unsupported authored rule 19"
        with self.assertRaisesRegex(ValueError, "Unsupported authored rule"):
            bot_rotation.authored_next(snapshot)

    def test_missing_native_authored_data_is_not_generic_permission(self):
        with self.assertRaisesRegex(ValueError, "not loaded"):
            bot_rotation.authored_next({"available": False})
        snapshot = {"available": True, "next_spell": 0, "failure_reason": ""}
        self.assertIsNone(bot_rotation.authored_next(snapshot))

    def test_only_known_active_direct_enemy_damage_is_selected(self):
        spells = bot_rotation.load_spells(self.db2, [30451, 44425, 137018])
        self.assertEqual({spell["id"] for spell in spells}, {30451, 44425})
        self.assertEqual(bot_rotation.choose(spells, {}, 0)["id"], 30451)

    def test_highest_coefficient_available_not_fabricated_priority(self):
        spells = bot_rotation.load_spells(self.db2, [30451, 44425])
        self.assertEqual(bot_rotation.choose(spells, {30451: 3000}, 1000)["id"], 44425)
        self.assertIsNone(bot_rotation.choose(spells, {30451: 3000, 44425: 3000}, 1000))

    def test_frostbolt_missile_damage_is_not_lost_by_parent_spell_identity(self):
        spells = bot_rotation.load_spells(self.db2, [116], direct_only=False)
        self.assertEqual(len(spells), 1)
        self.assertTrue(spells[0]["damage"])
        self.assertEqual(spells[0]["damage_ids"], [228597])
        self.assertAlmostEqual(spells[0]["coefficient"], 2.44799995)

    def test_db2_cast_time_and_gcd_are_preserved(self):
        spells = bot_rotation.load_spells(self.db2, [30451, 44425])
        blast = next(s for s in spells if s["id"] == 30451)
        self.assertEqual(blast["cast_ms"], 2250)
        self.assertEqual(blast["gcd_ms"], 1500)
        self.assertGreater(blast["coefficient"], 1)
        self.assertEqual(blast["source"]["SpellEffect"][0]["SpellID"], "30451")


if __name__ == "__main__":
    unittest.main()
