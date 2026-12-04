from contextlib import redirect_stderr
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]


def load_publisher():
    spec = importlib.util.spec_from_file_location('apply_mounts', ROOT / 'scripts/apply_mount_model_assets.py')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def make_package(module, package, canonical, replacements):
    package.mkdir()
    artifacts = []
    for relative, content in replacements.items():
        source, target = package / relative, canonical / relative
        source.parent.mkdir(parents=True, exist_ok=True)
        source.write_bytes(content)
        artifacts.append({
            'path': relative,
            'source_sha256': module.sha(source),
            'bytes': len(content),
            'expected_before_sha256': module.sha(target) if target.exists() else None,
        })
    (package / 'manifest.json').write_text(json.dumps({
        'canonical_data': str(canonical), 'expected_index_inputs': {}, 'artifacts': artifacts,
    }))
    return package


class PublicationTests(unittest.TestCase):
    def test_sequential_packages_have_independent_backups(self):
        module = load_publisher()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            canonical = root / 'canonical'
            (canonical / 'db2').mkdir(parents=True)
            relative = 'db2/receipt.json'
            target = canonical / relative
            target.write_bytes(b'original')
            first = make_package(module, root / 'batch-01', canonical, {relative: b'first'})
            module.publish(first)
            second = make_package(module, root / 'batch-02', canonical, {relative: b'second'})
            module.publish(second)
            self.assertEqual(target.read_bytes(), b'second')
            self.assertEqual((root / 'batch-01-canonical-before' / relative).read_bytes(), b'original')
            self.assertEqual((root / 'batch-02-canonical-before' / relative).read_bytes(), b'first')

    def test_backup_collision_refuses_entire_package_before_writes(self):
        module = load_publisher()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            canonical = root / 'canonical'
            canonical.mkdir()
            (canonical / 'first').write_bytes(b'old-first')
            (canonical / 'late').write_bytes(b'old-late')
            package = make_package(module, root / 'batch', canonical, {
                'first': b'new-first', 'late': b'new-late',
            })
            backup = root / 'batch-canonical-before'
            backup.mkdir()
            (backup / 'late').write_bytes(b'existing backup')
            with self.assertRaises(FileExistsError):
                module.publish(package)
            self.assertEqual((canonical / 'first').read_bytes(), b'old-first')
            self.assertEqual((canonical / 'late').read_bytes(), b'old-late')
            self.assertEqual((backup / 'late').read_bytes(), b'existing backup')

    def test_late_publication_failure_rolls_back_replacements_and_additions(self):
        module = load_publisher()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            canonical = root / 'canonical'
            canonical.mkdir()
            (canonical / 'first').write_bytes(b'old-first')
            (canonical / 'late').write_bytes(b'old-late')
            package = make_package(module, root / 'batch', canonical, {
                'first': b'new-first', 'addition': b'new-file', 'late': b'new-late',
            })
            replace = Path.replace

            def fail_late(temporary, target):
                if target == canonical / 'late':
                    raise OSError('injected publication failure')
                return replace(temporary, target)

            with patch.object(Path, 'replace', fail_late):
                with self.assertRaisesRegex(OSError, 'injected publication failure'):
                    module.publish(package)
            self.assertEqual((canonical / 'first').read_bytes(), b'old-first')
            self.assertEqual((canonical / 'late').read_bytes(), b'old-late')
            self.assertFalse((canonical / 'addition').exists())
            self.assertEqual((root / 'batch-canonical-before/first').read_bytes(), b'old-first')
            self.assertEqual((root / 'batch-canonical-before/late').read_bytes(), b'old-late')
            self.assertEqual(sorted(path.name for path in canonical.iterdir()), ['first', 'late'])

    def test_keyboard_interrupt_after_rename_restores_every_attempted_file(self):
        module = load_publisher()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            canonical = root / 'canonical'
            canonical.mkdir()
            (canonical / 'first').write_bytes(b'old-first')
            (canonical / 'late').write_bytes(b'old-late')
            package = make_package(module, root / 'batch', canonical, {
                'first': b'new-first', 'addition': b'new-file', 'late': b'new-late',
            })
            replace = Path.replace

            def interrupt_after_rename(temporary, target):
                content = temporary.read_bytes()
                result = replace(temporary, target)
                if target == canonical / 'late' and content == b'new-late':
                    raise KeyboardInterrupt('after rename')
                return result

            with patch.object(Path, 'replace', interrupt_after_rename):
                with self.assertRaisesRegex(KeyboardInterrupt, 'after rename'):
                    module.publish(package)
            self.assertEqual((canonical / 'first').read_bytes(), b'old-first')
            self.assertEqual((canonical / 'late').read_bytes(), b'old-late')
            self.assertFalse((canonical / 'addition').exists())
            self.assertEqual(sorted(path.name for path in canonical.iterdir()), ['first', 'late'])

    def test_failed_rollback_reports_actual_bytes_and_recovery_paths(self):
        module = load_publisher()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            canonical = root / 'canonical'
            canonical.mkdir()
            (canonical / 'first').write_bytes(b'old-first')
            (canonical / 'late').write_bytes(b'old-late')
            package = make_package(module, root / 'batch', canonical, {
                'first': b'new-first', 'addition': b'new-file', 'late': b'new-late',
            })
            backup = root / 'batch-canonical-before'
            replace = Path.replace

            def fail_publication_and_rollback(temporary, target):
                content = temporary.read_bytes()
                if target == canonical / 'late' and content == b'new-late':
                    raise KeyboardInterrupt('publication interrupted')
                if target == canonical / 'first' and content == b'old-first':
                    raise OSError('rollback blocked')
                return replace(temporary, target)

            output = io.StringIO()
            with redirect_stderr(output), patch.object(Path, 'replace', fail_publication_and_rollback):
                with self.assertRaises(BaseExceptionGroup) as error:
                    module.publish(package)
            self.assertIsInstance(error.exception.exceptions[0], KeyboardInterrupt)
            self.assertIsInstance(error.exception.exceptions[1], OSError)
            self.assertEqual((canonical / 'first').read_bytes(), b'new-first')
            self.assertEqual((canonical / 'late').read_bytes(), b'old-late')
            self.assertFalse((canonical / 'addition').exists())
            self.assertEqual((backup / 'first').read_bytes(), b'old-first')
            self.assertEqual((backup / 'late').read_bytes(), b'old-late')
            self.assertIn(f'new: {canonical / "first"}; backup: {backup / "first"}', output.getvalue())
            self.assertIn(f'old: {canonical / "late"}; backup: {backup / "late"}', output.getvalue())
            self.assertIn(f'old: {canonical / "addition"}; backup: none (original absent)', output.getvalue())
            self.assertEqual(sorted(path.name for path in canonical.iterdir()), ['first', 'late'])

    def test_two_artifacts_cannot_target_same_canonical_file_through_alias(self):
        module = load_publisher()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            canonical = root / 'canonical'
            (canonical / 'db2/versioned').mkdir(parents=True)
            (canonical / 'db2/active').symlink_to('versioned', target_is_directory=True)
            target = canonical / 'db2/versioned/receipt.json'
            target.write_bytes(b'old')
            package = make_package(module, root / 'batch', canonical, {
                'db2/active/receipt.json': b'one', 'db2/versioned/receipt.json': b'two',
            })
            with self.assertRaisesRegex(ValueError, 'duplicate canonical artifact destination'):
                module.publish(package)
            self.assertEqual(target.read_bytes(), b'old')
            self.assertFalse((root / 'batch-canonical-before').exists())

    def test_default_validates_without_writing_and_apply_rejects_changed_destination(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            canonical = root / 'canonical'
            package = root / 'package'
            canonical.mkdir()
            package.mkdir()
            (canonical / 'cache').mkdir()
            (canonical / 'cache/index.json').write_bytes(b'old')
            (package / 'cache').mkdir()
            (package / 'cache/index.json').write_bytes(b'new')
            spec = importlib.util.spec_from_file_location('apply_mounts', ROOT / 'scripts/apply_mount_model_assets.py')
            module = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(module)
            manifest = {'canonical_data': str(canonical), 'expected_index_inputs': {}, 'artifacts': [{
                'path': 'cache/index.json', 'source_sha256': module.sha(package / 'cache/index.json'),
                'bytes': 3, 'expected_before_sha256': module.sha(canonical / 'cache/index.json')}]}
            (package / 'manifest.json').write_text(json.dumps(manifest))
            module.validate(package)
            self.assertEqual((canonical / 'cache/index.json').read_bytes(), b'old')
            (canonical / 'cache/index.json').write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError, 'before hash'):
                module.publish(package)
            self.assertEqual((canonical / 'cache/index.json').read_bytes(), b'changed')

    def test_apply_publishes_additive_asset_and_refuses_changed_source(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            canonical, package = root / 'canonical', root / 'package'
            canonical.mkdir()
            package.mkdir()
            (canonical / 'cache').mkdir()
            (package / 'mount.m2').write_bytes(b'authentic-test-payload')
            spec = importlib.util.spec_from_file_location('apply_mounts', ROOT / 'scripts/apply_mount_model_assets.py')
            module = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(module)
            manifest = {'canonical_data': str(canonical), 'expected_index_inputs': {}, 'artifacts': [{
                'path': 'mount.m2', 'source_sha256': module.sha(package / 'mount.m2'),
                'bytes': 22, 'expected_before_sha256': None}]}
            (package / 'manifest.json').write_text(json.dumps(manifest))
            (package / 'mount.m2').write_bytes(b'corrupted')
            with self.assertRaisesRegex(ValueError, 'source hash'):
                module.publish(package)
            self.assertFalse((canonical / 'mount.m2').exists())
            (package / 'mount.m2').write_bytes(b'authentic-test-payload')
            manifest['artifacts'][0]['bytes'] = len(b'authentic-test-payload')
            (package / 'manifest.json').write_text(json.dumps(manifest))
            module.publish(package)
            self.assertEqual((canonical / 'mount.m2').read_bytes(), b'authentic-test-payload')


if __name__ == '__main__':
    unittest.main()
