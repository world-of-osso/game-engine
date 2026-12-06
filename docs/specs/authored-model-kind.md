# Authored model kind

Native game-object displays and spell effects can reference either M2 or WMO roots through numeric model FDIDs. The model kind selects the renderer independently of gameplay behavior. Retail parity of the dispatch rule is **UNVERIFIED**.

## What it must do

- [x] Resolve the kind in the requested product namespace from the selected receipt and authoritative listfile path. Reject disagreements with the actual file header; do not try another parser.
- [x] Render an admitted ordinary game-object WMO through its root, groups and materials. Nonrenderable objects must not request a model.
- [x] Preserve the immediate authored floor collision of type-15 WMO game objects.
- [x] Keep normal M2 game objects and spell models on the M2 renderer.
- [x] Attach held WMO spells to their authored attachment with the authored transform. Remove the scene when the held effect ends.
- [ ] A WMO missile follows the missile's flight and teardown; the shared scene attachment path is implemented but not independently verified.
- [x] Offline closure requests the same kind as native for admitted game-object and spell references.

## How it works

- [Offline asset closure](offline-asset-closure.md)
- [Spell visuals](spell-visuals.md)

## Implementation inventory

- `godot/rust/src/assets/model_kind.rs`: shared model-kind resolution and header validation.
- `godot/rust/src/game_objects.rs`, `game_objects/transport_wmo.rs`: model display and transport rendering.
- `godot/rust/src/spell_assets.rs`, `spell_effects/models.rs`: worker loading and spell scene attachment.
- `scripts/closure_seeds.py`, `scripts/closure_spell_seeds.py`: matching closure roots.

## Tests asserting this spec

- `godot/rust/src/assets/model_kind.rs`: real WMO/M2 headers and kind mismatch test.
- `godot/network/examples/native_input_fixture/wmo_kind.rs`, `godot/tests/world_authored_model_kind.gd`: native Forever loopback rendering, transport collision, M2 GO and M2 aura controls, WMO aura attach/remove.
- `scripts/tests/test_closure_game_objects.py`: actual template 20816/display 628 and transport control.
- `scripts/tests/test_closure_spells.py`: actual airship aura spell 468212 and M2 controls.

## Known gaps (current cycle)

- [ ] Determine an authored duration rule for one-shot WMO kits with no M2 animation clip; reject explicitly until then. The identified airship attachments are held AuraStart/AuraEnd effects.
- [ ] Independently verify the WMO missile visual path and more than one admitted WMO game-object display.

## Out of scope

- Retail loader parity claims without direct evidence.
- Changes to source data, transport gameplay, or general game-object admission.
