# M2 instance-uniform buffer overflow

ShadowyEffect's five instance uniforms were added to the shared M2 shader, which is used by world meshes. The resulting Godot instance-uniform buffer overflow occurred during world load. ShadowyEffect now uses a temporary material overlay on only the affected unit; the shared M2 shader has no ShadowyEffect instance uniforms.

## Content

### Evidence and cause

VERIFIED, supplied private live report: the affected branch logged 14,456 `Too many instances using shader instance variables` errors and 24,949 `instance_buffer_pos.has(p_instance)` errors before any cast; its master control logged zero. The report records cyan output on the sky, a projected disc, fence posts and a cart piece.

VERIFIED, supplied report's Godot 4.7.2 source inspection: each geometry instance whose shader declares instance uniforms reserves 16 entries in the 65,536-entry global instance-uniform buffer. The affected `m2.gdshader` declared five ShadowyEffect instance uniforms and is shared by M2 batch meshes.

INFERRED, root-cause interpretation: applying those uniforms to the shared M2 shader exhausted the buffer during world load. The reported cyan pixels on failed instances are consistent with invalid instance-buffer positions; their exact sampled data was not measured.

### Correction

`m2.gdshader` no longer declares or evaluates ShadowyEffect instance uniforms. `shadowy.rs` creates a `ShaderMaterial` from `shadowy_overlay.gdshader` and attaches it only to the active effect owner's M2 meshes while render strength is positive. It detaches the overlay on expiry, visual replacement or reset. Material creation, parameter changes and mesh rebinding are counted through `rebuild_guard`.

The overlay remains an inferred view-facing additive rim and linear fade, not verified Retail pixel parity. `AttachPos` and `CurveID` behavior remain unresolved.

### Proof boundary

VERIFIED, TEST: `shadowy_overlay_contract.gd` created 4,100 mesh instances with the shared M2 shader and processed two headless frames without buffer-overflow errors; `test_shadowy_overlay_contract.py` passed. The fixture also loaded `shadowy_effect_live.gd` and exercised the overlay shader. This checks script parsing and shader compilation, not the live target-scope assertions. The private live server/capture proof remains separately coordinated.

## Sources

- Supplied live report: `/syncthing/AgentShared/2026-11-14/kit-target-shadowy/README.md` — branch/master comparison and pinned Godot source inspection.
- [M2 shader](../../godot/shaders/m2.gdshader) — shared world shader.
- [ShadowyEffect runtime](../../godot/rust/src/spell_effects/shadowy.rs) — per-unit overlay lifecycle.
- [ShadowyEffect overlay shader](../../godot/shaders/shadowy_overlay.gdshader) — inferred additive rim.
- [Spell visuals spec](../../specs/spell-visuals.md) — feature contract and test inventory.

## See Also

- [[spell-visuals#area-trigger-target-routing-and-shadowyeffect--2026-11-14]] — DB2 routing and the inferred ShadowyEffect rendering boundary.
