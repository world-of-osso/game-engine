from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from refresh_db2_translations import import_table, regenerate_translations
from db2_route_fixture import write_retail_csv_routes

GODOT = Path.home() / '.cache/game-engine/godot/4.7.2-pr123946-pr123546-pr123391-matlist-bonepose-present-audiobus/godot-4.7.2-pr123946-pr123546-pr123391-matlist-bonepose-present-audiobus'


class TranslationTest(unittest.TestCase):
    def test_native_import_never_sees_unreceipted_or_changed_csv(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            catalog = root / 'db2/active'
            catalog.mkdir(parents=True)
            source = catalog / 'Atlas.csv'
            source.write_text('ID,Width\n1,21\n')
            project = root / 'project'
            with self.assertRaises(FileNotFoundError):
                import_table(source, project, root / 'not-an-executable')
            self.assertFalse((project / source.name).exists())
            write_retail_csv_routes(root)
            source.write_text('ID,Width\n1,22\n')
            with self.assertRaisesRegex(ValueError, 'SHA-256 differs'):
                import_table(source, project, root / 'not-an-executable')
            self.assertFalse((project / source.name).exists())

    def test_native_imported_resources_preserve_current_csv_values(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            catalog = root / 'db2/active'
            catalog.mkdir(parents=True)
            source = catalog / 'Atlas.csv'
            source.write_text('CommittedName,Width,Height\nhotkey,21,24\n')
            second = catalog / 'Buff.csv'
            second.write_text('CommittedName,Duration\nward,9\n')
            write_retail_csv_routes(root)
            output = root / 'translations'
            receipt = regenerate_translations([source, second], output, GODOT)
            self.assertIn('Atlas.Width.translation', receipt['artifacts'])
            script = output / 'inspect.gd'
            script.write_text('extends SceneTree\nfunc _initialize():\n\tvar art = load("res://Atlas.Width.translation")\n\tif art.get_message("hotkey") != "21":\n\t\tquit(1)\n\t\treturn\n\tvar buff = load("res://Buff.Duration.translation")\n\tif buff.get_message("ward") != "9":\n\t\tquit(1)\n\t\treturn\n\tquit(0)\n')
            result = subprocess.run([str(GODOT), '--headless', '--path', str(output), '--script', str(script)], capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)


if __name__ == '__main__':
    unittest.main()
