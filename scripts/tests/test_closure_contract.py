"""The closure requires a contract from the current native selector sources."""

import json
from pathlib import Path
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from closure_contract import ROOT, load_contract


class NativeContractTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.checkout = Path(directory.name) / "engine"

    def test_missing_export_requires_regeneration(self):
        with self.assertRaisesRegex(ValueError, "Regenerate.*export_asset_closure_contract"):
            load_contract(self.checkout)

    def test_source_edit_invalidates_previously_exported_contract(self):
        contract = Path("target/asset-closure-contract.json")
        (self.checkout / contract.parent).mkdir(parents=True)
        shutil.copyfile(ROOT / contract, self.checkout / contract)
        sources = json.loads((ROOT / contract).read_text())["source_sha256"]
        for relative in sources:
            source = self.checkout / relative
            source.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / relative, source)
        voice_source = self.checkout / "godot/core/src/spell_visual_voice.rs"
        with voice_source.open("a") as stream:
            stream.write("\n// Edited after export.\n")
        with self.assertRaisesRegex(ValueError, "stale Rust source: .*spell_visual_voice.rs"):
            load_contract(self.checkout)
