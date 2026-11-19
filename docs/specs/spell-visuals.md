# Spell visuals

The Godot client selects Retail DB2 spell visuals and plays their event kits on units. Selection lives in `godot/core/src/spell_visual.rs`; native cast routing lives in `godot/rust/src/spell_effects/`. See [resolution and source evidence](../wiki/systems/spell-visuals.md#local-specialization-selection-2026-10-07).

## What it must do

- [x] Area-trigger replay uses only `SpellVisualEvent.TargetType` 3 kits; caster, unit-target and missile kits stay on their authored owners. `SpellXSpellVisual` still selects the visual variant before event routing.
- [x] Type-7 `SpellVisualKitEffect` rows resolve all exported `ShadowyEffect` fields and expose the inferred timed render envelope; `consecration_caster_kit_resolves_shadowy_effect_1402` asserts the concrete 59536→1402 row and fade values.
- [x] The shared M2 shader has no instance uniforms; `shadowy_overlay_contract.gd` creates 4,100 M2-shader mesh instances and processes headless frames, while `test_shadowy_overlay_contract.py` fails on global instance-uniform buffer errors.
- [ ] While a ShadowyEffect has positive render strength, only its target unit's meshes receive the temporary overlay; the overlay is removed at expiry and when the visual changes. The live fixture asserts target scope and cleanup.
- [ ] A real Forever Paladin cast of Consecration starts kit 59536 on the caster and produces before/during/after captures for lead review. The view-facing additive rim, color blending and linear fade are inferred; exact `AttachPos`/`CurveID` and Retail pixel parity remain unverified.
- [x] Local casts use the latest spellbook specialization from `SpecializationChanged`, mapped from `ChrSpecialization.ID` to zero-based `OrderIndex`, when evaluating `PlayerCondition.ChrSpecializationIndex`. Cast, precast/channel, aura, missile and prefetch selection use the same caster context.
- [x] With the same two-handed sword, Slam 1464 chooses active12.1.5.70391 Arms visual190513 / cast kit278884 and Fury visual97446 / cast kit128672; animations812/818 remain distinct.
- [x] Before specialization is received, skip specialization comparison rather than assuming the first spec. For Slam with a two-handed sword, active12.1.5.70391 chooses visual190513 / kit278884. This follows the reference evaluator; direct Retail startup visual timing remains unverified.
- [x] Other casters keep the existing no-spec selection behavior; never apply the local player's specialization to remote players or NPCs.

## Toy conditional visuals (2026-10-10)

- [x] Evaluate a single caster AuraSpellID/stack requirement from replicated UnitAuras, including its AuraSpellLogic65536 inversion. Spitzy261981 selects visual74073 without aura181943 and refuses that visual when181943 is present.
- [x] Unknown multi-aura logic, ModifierTree and other unsupported requirements remain unavailable, never bypassed. Scoots1280563/ModifierTree303980 remains blocked by absent local data.
- [ ] Procedural cloak kit106563/Type17 payload is not present in the local export; no model mapping is invented.

Behavioral fixture: `godot/core/tests/spell_visual.rs::toyfx6_spitzy_inverted_aura_condition_shows_without_disabling_aura`. Actual journal Spitzy kits/models were captured in both configured skins; precise rear-view attachment alignment and live present-aura exclusion are not certified. Mortar live acceptance remains pending; see the [toy evidence boundary](../wiki/systems/toy-box.md#toy-effects6-conditional-selection-and-summon-coverage-2026-10-10).

## Consumption visuals (2026-11-18)

- [x] Retail 12.1.5.70448: Tough Jerky (`117`, ItemEffect `3`) uses Food `433` → visual `51`; Tough Hunk of Bread (`4540`, ItemEffect `433`) uses Food `1291822` → visual `81099`. Both use AuraStart → AuraEnd kit `104405` (bread FDID `960850`, attach `1`). Refreshing Spring Water (`159`, ItemEffect `5`) uses Drink `1291950` → visual `281`; cast kit `438` has `SpellVisualAnim 233`, loop ID `61`, and aura kit `247` holds tankard FDID `167090` at attachment `22`.
- [x] **INFERRED** from `Emotes 418` (`STATE_EAT`, animation `61`) and the Drink kit's explicit animation: held hit-unit kits with consumption sounds `3373`/`3374` use the same loop where no unit animation is authored. Explicit spell-kit animations take precedence. `godot/core/tests/spell_visual.rs::retail_meal_and_drink_kits_hold_the_eating_clip_and_authored_props` checks both food spells and the water spell's held and one-shot kits.
- [x] Eating and drinking keep the seated pose without ground-foot correction. The bread follows the moving right palm at its authored offset and scale; the tankard follows the right spell hand. See [source and capture notes](../wiki/systems/spell-visuals.md#seated-food-and-drink).

## Detection aura visibility (2026-10-31)

- Auras with a unit-owned apply-aura effect and `EffectAura` 17 or 19 (stealth/invisibility detection) show their AuraStart and AuraEnd visual kits only when the local viewer has an active aura with `EffectAura` 16 or 18 (stealth/invisibility). Direct, area and pet aura effects follow TrinityCore's `IsUnitOwnedAuraEffect`; other aura visuals are unchanged.
- A viewer entering concealment starts already-present detection aura visuals; leaving it removes those visuals without playing their AuraEnd kits. Actual aura removal plays AuraEnd only while visible.
- Observations: a [Wowhead Officer Jaxon comment](https://www.wowhead.com/mop-classic/npc=14423/officer-jaxon) reports seeing the eye only while stealthed; [Warcraft Wiki](https://warcraft.wiki.gg/wiki/Stealth_(mechanic)) identifies his eye as a stealth-detection indicator. The comment is historical; current Retail behavior was not independently captured. Generalizing it to these aura types is an approved project policy. No DB2 visibility bit was established: link4992 viewer/caster conditions and visual8089/kit7034 flags are zero; model attach279645 flags12 have unknown semantics.
- The separate quest detection ground circle is out of scope.

## Aura procedural alpha (2026-10-27)

- [ ] Type-1 procedural subtype 14 reads `SpellProceduralEffect.Value_0`, clamps it to 0–1, and applies it to the kit's target while an AuraStart→AuraEnd kit is active. Invisibility 66 / kit 42982 uses 0.5.
- [ ] Overlapping aura alpha modifiers use the minimum alpha, a project policy; removing the last modifier restores the mesh's prior transparency. New or replaced unit visuals receive active modifiers.
- [ ] Cast→OneShot subtype-14 kits remain a named gap because their restore timing is unknown. Other procedural subtypes are unchanged.

## Positioner attachment (2026-10-30)

- [ ] Resolve a model's nonzero Positioner through its first state's position entry. For SrcValType 1, use nonnegative SrcVal as the attachment override; -1 leaves the authored AttachmentID unchanged, as in the viewer. This mapping is inferred: Wowhead's viewer consumes a pre-resolved Positioner as an attachment index, and Champion's Spear's casthand model has SrcVal 22 (SpellRightHand). The viewer does not expose the raw SrcValType mapping.
- [ ] Log and count positioners with unsupported or missing position entries; retain the model's AttachmentID for those cases. Other positioner transforms and state transitions are not implemented.
- [ ] Prove the native placement and Forever before/after pixels for Champion's Spear and three other census cases.

## Attached model scale (2026-11-13)

- [x] Every kit model attached to a unit, including a `None`/unit-origin attachment, multiplies its authored scale and offset by the owner's visible body-mesh height divided by the Human male reference height (`2.117911` model units). The reference is `CreatureModelData.GeoBox_5 - GeoBox_2` for model FDID 1011653 in active and Forever 1.60.1.70205 exports; the native fixture checks Zandalari Troll and Gnome ratios. Forever Divine Shield chain parity remains unverified.
- [x] Detached AreaTrigger model scale uses the `SpellVisualKitModelAttach.Scale × SpellVisualEffectName.Scale` product, clamped to that effect-name row's populated allowed range. Do not use `trigger_radius / EffectRadius`.

## Projected area-trigger ground masks (2026-11-14)

- [x] Consecration and Death and Decay bind their authored three-texture projected batches. Slots 0 and 1 use their texture transforms; slot 2 samples projected X/Y directly. The section mapping uses its vertices and first three authored UVs.
- [x] The diagnostic renderer does not apply the three-alpha product discard unconditionally; a Vulkan pixel test retains a sub-threshold sample. This does not select the live Retail permutation.
- [x] Consecration batch 0 uses weight track 0 for mesh opacity; the near-0.4 track is not that opacity input. Signed colour-alpha and texture-weight keys use the 1/32767 scale. Material blend 7 maps to GX blend 13; sampler flag 4 gives transparent BORDER on slots 0 and 2, and flag 3 wraps slot 1. Fixed-function state is still conditional on the Retail pass.
- [x] Behavioral tests cover the selected full weight track, animated colour alpha, transparent BORDER sampling, projected texture transforms, and round slot-2 masks with transparent corners. These local Vulkan tests are not live shape acceptance.
- [ ] A live Forever top-down capture shows a round, mostly filled gold-veined disc at Retail scale, with the target cleared. Repeat the check for Death and Decay.
- [x] VERIFIED (Retail 12.1.5.70688 selection tables and supplied DX50 work copy; historical asset build UNKNOWN): the 16-bit pixel request value selects that directory index in bundle 2977230. Entries 2, 3, 6 and 7 contain 0, 1, 0 and 1 three-alpha discard instructions. Do not deduplicate entries by shared program body.
- [ ] UNKNOWN (Retail 12.1.5.70688 default draw and static acceptance): the default batch-0 pixel position, complete colour/fog output and volume producer remain unresolved. Entry 7 uses product alpha as a discard input, not as its base output alpha; do not apply its discard or output-alpha behavior to the other entries. Keep diagnostic output unpromoted. Projected-Z upload and AreaTrigger shape/curve behavior also remain UNKNOWN.

## Owner attachment ordering (2026-10-10)

- An available type2 kit model waits while its target unit's visual request is pending. Readiness requires the authored start delay and owner completion; A resolved -1/unit-origin placement does not require a model.
- Owner completion never restarts a kit: held effects join their elapsed phase; expired one-shots remain expired. Cast/aura end still removes pending held effects.
- Distinguish an unavailable owner visual after loading from a loaded model missing its authored attachment. Never invent attachment points or reinterpret model load failure as an attachment-ID mapping gap.

Regression: `spell_effects::tests::spell_kit_attach_waits_for_owner_without_restarting_its_timeline`, using local spell10848/kit989 and display5233/model124640, attachment19/bone4. [Investigation and evidence](../wiki/investigations/spell-kit-attach.md).

## How it works

- [Spell visual resolution, DB2 rows and references](../wiki/systems/spell-visuals.md#local-specialization-selection-2026-10-07)

## Implementation inventory

- `godot/core/src/spell_visual.rs` — DB2 specialization metadata, condition evaluation and visual/kit selection.
- `godot/core/src/m2_material.rs` / `godot/rust/src/assets/material.rs` — projected batch selection and texture binding.
- `godot/shaders/m2.gdshader` — M2 material sampling; the projected case remains a no-discard diagnostic.
- `godot/rust/src/combat_visuals.rs` — account specialization supplied before combat events and frame synchronization.
- `godot/rust/src/spell_effects/kits.rs` — detached AreaTrigger scale-range selection; no trigger-radius ratio.
- `godot/rust/src/spell_effects.rs` — local specialization identity and prefetch invalidation.
- `godot/rust/src/spell_effects/shadowy.rs` — per-unit overlay material and effect lifetime.
- `godot/shaders/m2.gdshader` — shared M2 shader without ShadowyEffect instance uniforms.
- `godot/shaders/shadowy_overlay.gdshader` — inferred additive ShadowyEffect rim.
- `godot/tests/shadowy_overlay_contract.gd` — renderer capacity fixture using 4,100 M2-shader meshes and loading the live fixture.
- `scripts/agent/test_shadowy_overlay_contract.py` — captures Godot output and fails on instance-uniform overflow or shader errors.
- `godot/tests/shadowy_effect_live.gd` — private Forever cast, target-only overlay assertions and timed captures.
- `godot/rust/src/spell_effects/casts.rs` — local-only caster context used by visual selection and prefetch.
- `godot/rust/src/player_spells.rs` / `account.rs` — existing authoritative specialization reception/state; no protocol change.

## Tests asserting this spec

- `godot/core/tests/spell_visual.rs::area_trigger_and_caster_kits_follow_authored_event_targets`
- `godot/core/tests/spell_visual.rs::consecration_caster_kit_resolves_shadowy_effect_1402`
- `godot/tests/shadowy_overlay_contract.gd` — submits 4,100 meshes with the shared M2 shader and exercises the overlay shader.
- `scripts/agent/test_shadowy_overlay_contract.py` — fails if Godot reports global instance-uniform overflow or shader compilation errors.
- `godot/tests/shadowy_effect_live.gd` — real private-server Paladin cast, target-only overlay scope, cleanup and before/during/after captures.
- `godot/core/tests/spell_visual.rs::specialization_slam_picks_arms_and_fury_cast_kits_with_the_same_two_handed_sword`
- `godot/rust/src/spell_effects/casts.rs::specialization_tests` — fresh spell state, Arms→Fury transition, local-only filtering and missing specialization.
- `godot/tests/spell_visual_model_scale.gd` — real-data Zandalari/Gnome attached-model scale behavior and optional image capture.
- `godot/core/tests/disc_batches.rs` — projected section-coordinate reconstruction, track 0 selection, and real mask assets.
- `godot/core/tests/spell_visual.rs::area_trigger_ground_models_use_effect_name_scale_and_allowed_range` — target scale products and range clamps.
- `godot/tests/m2_material_pixels.gd` / `godot/tests/projected_ground_mask_pixels.gd` — shader slot transforms and Vulkan pixels from the real projected batches and masks; full-material and live-disc acceptance remain separate.

At `82ad03641`, the native/core specialization filter passed (three feature tests plus one existing icon test), then all nine `game-engine-core --test spell_visual` tests passed. Wrong Fury kit was reproduced before the fix. Changed-file rustfmt and whitespace checks passed; no compiler warnings in either GREEN log. Logs: `/tmp/claude/specvisuals.full.log` and `/tmp/claude/specvisuals-regression.full.log`. Tests assert state-to-DB2 selection, not rendered casts; event/prefetch wiring is source-audited and compiled.

## Known gaps (current cycle)

- [ ] Remote-player/NPC specialization is not replicated. Specialization-conditioned selection remains approximate for those casters.
- [ ] The local renderer reconstructs section UV coordinates from section positions and authored UVs. The Retail padding scalar and active live callback arm remain UNKNOWN.
- [ ] The previous private scene dump showed `SpellEffect1248077` but its 3× crop showed no round disc. The current branch still needs fresh live Forever captures for both spells.
- [ ] The local detached scale now follows the effect-name/attachment product and row range. Exact Retail world dimensions remain unverified because additional runtime scale, shape and frame inputs are unknown.
- [ ] Live cast/rendered-image parity for both specs and Retail's fresh-login timing are unverified. Existing `godot/tests/spellcast_anim.gd` requires a live test server; no offline specialization capture path was found.
- [ ] Retail ShadowyEffect pixel parity and the `AttachPos`/`CurveID` mappings are unverified; the local view-facing additive rim and linear fade are inferred rendering choices.

## Out of scope

Shared-protocol/game-server changes, remote specialization replication, unrelated condition types, unrelated renderer redesigns, and cache/builder policy changes.

## Active70391 sound regression

- [x] Battle Shout6673 resolves authored cast visual190617/kit279043/SoundKit368264 while keeping unit sound38 and both Human caster-voice assertions. Source chain and evidence: [active Battle Shout sound](../wiki/systems/spell-visuals.md#active-battle-shout-sound-chain--2026-10-15). This is a fixture refresh, not a sound-runtime change.

Active70391 refresh at4fe654f81: genuine core/native Slam REDs and Battle Shout sound RED → full core spell_visual17/17, native specialization5/5 (three Slam plus two existing icon controls). Core/native all-target check, workspace fmt and manual Rust readability pass; logs warning-free. No runtime changes or rendered/audio acceptance claim. Proof ledger: class-completeness6-2026-10-12/slam-proof-ledger.json; source receipts slam-active-source.json and battle-shout-active-source.json.
