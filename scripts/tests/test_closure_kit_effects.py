"""Concrete kit effect joins; cycles, absent rows, and unknown types stay explicit."""

from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).parents[1]))
from asset_closure import RawByteGraph
from db2_route_fixture import write_retail_csv_routes
from closure_seeds import Catalogs
from closure_spell_seeds import seed_spell_visuals


class KitEffectsTests(unittest.TestCase):
    def test_unit_sounds_use_native_voice_columns_only(self):
        from closure_kit_effects import KitEffectReferences

        # Retail CreatureSoundData rows 24 and 5878: FootstepID is a terrain
        # selector, Pet is another CreatureSoundData ID, and Fidget delays
        # are numeric durations. None is a native spell voice kit.
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            root = data / "db2/fixture"
            root.mkdir(parents=True)
            (root / "CreatureSoundData.csv").write_text(
                "ID,SoundExertionID,SoundInjuryID,SoundDeathID,SoundFootstepID,"
                "CreatureSoundDataIDPet,FidgetDelaySecondsMin,FidgetDelaySecondsMax,"
                "BattleShoutSoundID,SoundAggroID\n"
                "24,463,465,464,6,3344,0,0,0,466\n"
                "5878,94539,94540,94543,7,0,1,2,94546,94545\n"
                "7619,195018,195020,0,0,0,0,0,0,0\n"
                "7625,0,0,195035,0,0,0,0,0,0\n"
            )
            write_retail_csv_routes(data, root)
            graph = RawByteGraph(data, {}, "wow", "fixture")
            sounds = set()
            references = KitEffectReferences(graph, Catalogs(graph), set(), sounds, set())
            references.seed(10, 38, "unit sound BattleShout")
            references.seed(5, 24071, "direct kit")
            self.assertEqual(
                sounds - {0},
                {463, 465, 464, 94539, 94540, 94543, 94546, 24071, 195018, 195020, 195035},
            )

    def test_effect_assets_recursive_chain_and_shader_only_rows(self):
        tables = {
            "SpellMisc": "ID,SpellID\n",
            "SpellXSpellVisual": "ID,SpellID,SpellVisualID\n1,100,10\n",
            "SpellVisual": "ID\n10\n",
            "SpellVisualEvent": "ID,SpellVisualID,SpellVisualKitID\n1,10,30\n",
            "SpellVisualKit": "ID\n30\n",
            "SpellVisualKitModelAttach": "ID\n",
            "SpellVisualMissile": "ID\n",
            "SpellVisualEffectName": "ID,ModelFileDataID\n44,501\n",
            "SpellVisualKitEffect": "ID,ParentSpellVisualKitID,EffectType,Effect\n1,30,13,40\n2,30,11,41\n3,30,8,42\n4,30,17,43\n5,30,7,45\n6,30,7,999\n7,30,99,1\n",
            "BeamEffect": "ID,BeamID\n40,50\n",
            "SpellChainEffects": "ID,TextureFileDataID_0,TextureParticleFileDataID,SoundKitID,SpellChainEffectID_0\n50,601,602,70,51\n51,603,0,0,50\n",
            "DissolveEffect": "ID,TextureBlendSetID\n41,60\n",
            "TextureBlendSet": "ID,TextureFileDataID_0,TextureFileDataID_1\n60,604,605\n",
            "SpellEffectEmission": "ID,AreaModelID\n42,61\n",
            "SpellVisualKitAreaModel": "ID,ModelFileDataID\n61,500\n",
            "BarrageEffect": "ID,SpellVisualEffectNameID\n43,44\n",
            "ShadowyEffect": "ID\n45\n",
            "SoundKitEntry": "ID,SoundKitID,FileDataID\n1,70,700\n",
        }
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            root = data / "db2/fixture"
            root.mkdir(parents=True)
            for name, text in tables.items():
                (root / (name + ".csv")).write_text(text)
            write_retail_csv_routes(data, root)
            graph = RawByteGraph(data, {500: "world/area.m2", 501: "world/barrage.m2", 700: "sound/beam.ogg"}, "wow", "fixture")
            seed_spell_visuals(graph, Catalogs(graph), [100])
            self.assertEqual(
                sorted(graph.assets),
                [
                    (500, "m2"),
                    (501, "m2"),
                    (601, "blp"),
                    (602, "blp"),
                    (603, "blp"),
                    (604, "blp"),
                    (605, "blp"),
                    (700, "ogg"),
                ],
            )
            self.assertTrue(
                any(
                    c == "missing_metadata_row" and r == "ShadowyEffect ID=999"
                    for c, r, _ in graph.unresolved
                )
            )
            self.assertEqual(
                [
                    r
                    for c, r, _ in graph.unresolved
                    if c == "unsupported_spell_kit_effect"
                ],
                ["kit 30 effect type 99 effect 1"],
            )
            self.assertTrue(
                any(
                    c == "spell_kit_effect"
                    and status == "not_needed"
                    and "ShadowyEffect 45" in evidence
                    for c, _, status, evidence in graph.resolved
                )
            )


if __name__ == "__main__":
    unittest.main()
