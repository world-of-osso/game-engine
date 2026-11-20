# Character creation

> Root `src/` paths below name files deleted with the [retired Bevy client](godot-conversion.md#retired-bevy-client-user-decision-2026-10-02).

Character creation in `src/scenes/char_create/` and `godot/ui-model/src/ui/screens/char_create_component/` provides race/class selection, a live preview, customization and character creation. User-selected target: full supported customization and the locally available retail UI source. Architecture and reference provenance live in [character creation](../wiki/systems/character-creation.md).

## What it must do

### Reference and presentation

- [x] Retain `rsx!`/`Screen` authoring and native Bevy UI projection.
- [x] Use source-referenced faction columns, race/class sizes, body-type controls, category tabs, options column and navigation. Native-layout tests cover the reference geometry and shorter viewports; this is not a pixel-parity assertion.
- [x] Provide camera reset, zoom and rotation controls; appearance changes reach the live preview.
- [x] Resolve exact local artwork identities through FileDataIDs, including the authored portrait alpha mask, without machine-specific source directories or substitute images.
- [x] Child-art race, class, body-type and category buttons opt out of the toolkit default skin so only explicitly authored layers paint; camera controls retain their separately authored square treatment.
- [x] Present the DB category `Mirror` (ID 23) as an authored normal/selected icon tab, without a permanent raw-category caption.
- [x] Render push buttons (Back, Customize, Create Character, Randomize, Randomize Name and camera controls) with character select's button skin (`defaultbutton-nineslice-*` up/highlight/pressed/disabled from `godot/ui-model/src/ui/screens/default_button_atlas.rs`) and its button-text font and state colors, preserving wording, geometry and actions.
- [x] Lay out dropdown choices column-major: one column through 10 choices, then two through 24, three through 36 and four above that, compacting for the popup anchor, viewport and 100-pixel margin. Include MenuStyle2 content insets 3/6/3/7 and element 25590's asymmetric 23/18/23/28 nine-slice background; use subtle hover opacity.
- [x] Size dropdown rows from Retail content: 144 single-column, then 107 multi-column color, 136 multi-column named text, or 70 multi-column numeric-only. Derive columns from those widths.
- [x] Render a first swatch after the selectable 25-pixel number field; use half then full palette artwork for dual colors, support secondary-only colors, and anchor the 51×20 selected outline four pixels before the first effective swatch.
- [x] Center closed dropdown values at their Retail `ResizeLayoutFrame` width: 42 pixels for one effective swatch and 54 for dual swatches; cap named text at 126 pixels. Preserve the 150-pixel control and its input area.
- [x] Size circular hover artwork from the selected checked texture or unselected ring artwork, rather than the button hit area. Hover must remain centered and leave hit areas unchanged.
- [x] Keep choices and primary controls within tested viewport bounds; disabled controls must not emit selection actions.
- [x] Preserve the reference category tabs' 15-pixel hit insets so overlapping artwork does not steal neighboring clicks.

### Races and classes

- [x] Offer the 13 classes in Retail creation order (`classLayoutIndices`, Blizzard_CharacterCreate.lua:912). Monk, Demon Hunter and Evoker use their `ClassIcon_*` FileDataIDs and `ChrClasses.ClassColor` values.
- [x] Gate Monk, Demon Hunter and Evoker by Retail `CharBaseInfo` (FileDataID 1343386, 12.1.0.69933), the same table the server enforces. Monk is on every listed race except Dracthyr. Demon Hunter is on Night Elf, Blood Elf and Void Elf. Evoker is on Dracthyr only. The older classes keep their earlier lists.
- [x] Show Dracthyr (ChrRaces 52 Alliance, 70 Horde) in both allied columns. A Dracthyr selection defaults to Evoker (`ChrRaces.DefaultClassID` 13). The preview and the world model are the dragon form, `character/dracthyr/dracthyrdragon.m2` (ChrModel 89).
- [x] Fit both race columns above the navigation buttons at 1280×720, including six Horde allied races.
- [x] Offer the Demon Hunter horn, tattoo and blindfold choices (ChrCustomizationReq ClassMask 2048) and the Dracthyr dragon-form options.
- [x] Render `ChrCustomizationSkinnedModel` choices. A selected choice's collection M2 (`CollectionsFileDataID`) shows only submesh `GeosetType * 100 + GeosetID`. It is skinned to the character skeleton, with collection bones matched to character joints by `M2CompBone.boneNameCRC`, then by key-bone name. Its replaceable textures use the body skin (type 1, and type 8 by fallback) plus the raw material textures of the layout's other texture types, such as the Demon Hunter blindfold's type 9. This follows wow.export `update_skinned_models`, `buildBoneRemapTable` and `resolve_replaceable_textures`. Verified live in the creation preview: Night Elf Demon Hunter horns and blindfold (7760205), Dracthyr horns and armor pieces (4375631, 4489412), Mechagnome arm upgrade (2628212).

- [x] Preserve signed `ChrCustomizationGeoset.GeosetID`, `ChrCustomizationSkinnedModel.GeosetID` and `CharHairGeosets.GeosetID` in raw catalogs. Unknown negative selections are named in `CustomizationDb.unresolved_geoset_rows` on every catalog load; the exact diagnostic lines are emitted only on the first catalog projection per process, never remapped to geoset zero. Nonnegative projections remain unchanged. Canonical regression rows: Geoset 213, SkinnedModel 497/614, Hair 8594. Cache v5 invalidates v4's lossy negative-to-zero imports.
- [ ] Establish authored rendering meaning of GeosetID -1. Available wow.export c2fd7bd joins do not define it; [source investigation](../wiki/formats/db2-format.md#installed-csv-column-order-and-signed-selections).

### Survival backgrounds

- [x] In Forever, Survival replaces the class grid with icon buttons for Medic, Mechanic, Hunter, Builder, Farmer and Militia, in shared-protocol order. They fit in one centered row at 1280×720. Each has a visible name and a distinct icon from the installed Retail art.
- [x] Use the Retail `CharacterCreateClassButtonTemplate` circle mask, metal ring, hover and selected glow, and its disabled treatment if a choice is disabled. All six backgrounds are available to each survivor race. The row starts without a selection; a click selects only that background and enables Customize.
- [x] The hovered button owns a tooltip on its right with the background name, starting skills, kit and signature action; leaving the button hides it. Standard class choices and the [Survival creation request](game-mode-select.md#character-creation) do not change.

Tests: `godot/ui-model/tests/char_create.rs` checks the FileDataIDs, ring and hover art, disabled class treatment, and tooltip placement. `godot/tests/survival_background_icons.gd` drives the offline Forever creation screen: each icon has a rendered texture, each hover shows its tooltip, each click transfers the selected glow, and Customize opens after selection.

### Skyborne (Forever 1.60.1.70205)

- [x] Offer race 95 High Order Skyborne (Alliance), default Mage (8), classes 1,3,4,8,11; race 96 Windshaper Skyborne (Horde), default Shaman (7), classes 1,3,4,7,11. Use icon atlas FDID 8200220. Test: `skyborne_roster_uses_forever_names_classes_and_atlas` (UI data 9/9 passing).
- [x] Resolve both races through ChrModel 218/219 to body FDIDs 7478487/7478494, overriding Retail placeholders only for 95/96. Tests: `skyborne_known_forever_models_follow_db2_chain`, `every_race_reaches_its_chr_model_body`.
- [x] Use layouts 201/202 (2048×1024) and imported customization options/default-class skins without replacing Retail catalogs. Interpret only Skyborne-referenced Forever geoset and collection rows; retain unrelated wide values in the source cache and reject invalid selected rows. NPC queries apply the same scope to their displayed model and authored other form. Tests: `skyborne_imported_forever_catalog_and_retail_share_the_player_path`, `skyborne_catalog_overlays_models_effects_and_colliding_requirements`, `skyborne_compositor_uses_forever_layouts_without_replacing_retail` (targeted core 4/4 passing at `2d82554a`).
- [ ] Accept the native rendered preview for both races/body types, including customization and authored backdrop; in progress, not covered by CPU/layout tests.
- [x] Prove model-driven creation in the Forever skin for all ten pairs, both body types: authored race/class buttons → Customize → name → Create emits exactly one request with the selected race/class/sex and race-owned, eligible customization choices satisfying required-choice groups. Disabled class buttons emit no action and forced invalid selections leave the draft unchanged. Source: Forever `CharBaseInfo.csv` rows 888,889,898,899,900 (95: Warrior/Hunter/Rogue/Mage/Druid) and 891,892,893,901,903 (96: Warrior/Hunter/Rogue/Shaman/Druid), in `data/skyborn-handoff/2026-10-07-c1cdf6e/engine/db2/1.60.1.70205/`; `ChrRaces.csv` rows 95/96 provide names and defaults. Retail reference: `Blizzard_CharacterCreate/Blizzard_CharacterCreate.lua:951-965` enables classes using `classData.enabled`; `:696-709` submits the selected name. Test: `godot/rust/src/char_create/forever_flow_tests.rs`. Proof at `e24b0f2a7` on 2026-10-08: 10 tests passed, 0 failed, 20 distinct race/class/sex requests; evidence `data/diagnostics/charcreate10-2026-10-08/green.log` and `source-pairs.json`. Active Forever DB2 directory lacks `CharBaseInfo.csv`; the authentic staged packet supplies pair provenance, not invented runtime rows. No pair lacks the customization catalog needed for model creation. Model proof does not establish native transport, server persistence, or rendered acceptance.
- [ ] Verify native create/save/reload and world entry for Skyborne.

Proof boundaries: [Skyborne ledger](../../target/skyborne-proof-ledger.md); data provenance and implementation: [Forever overlay](../wiki/systems/forever-data.md). These checks do not establish rendered acceptance.

### Offline Skyborne acceptance

- [x] High Order Skyborne (95, Alliance, default Mage) and Windshaper Skyborne (96, Horde, default Shaman) render both body types without authentication.
- [x] Preview bodies resolve to M2 FDIDs 7478487/7478494, with visible geosets/materials and composed layout 201/202 body canvases at their catalog dimensions.
- [x] Creation offers exactly the catalog options having at least one choice selectable by a new character of the selected race/class; exclude NPC-only Eye Style. Raw Skyborne catalogs contain 18 male / 19 female options. Enabled class buttons are Warrior, Hunter, Rogue, Mage/Shaman, Druid with the faction's default selected on race selection. Race portraits use the cropped atlas FDID 8200220.
- [ ] Both races use their Forever-authored creation scene FDID 8035354; import its complete recursive M2/skin/texture/animation closure from local CASC. Native root/primary-skin rendering passes; textures 8026862/8026864 and fourth skin 8035745 remain unavailable locally.
- [x] Native idle poses change over time; four inspected screenshots show textured, non-T-pose bodies. Preview-only hide/restore pixel controls distinguish each body from its backdrop, and the fixture shuts down normally.

### Authored creation scenes

- [x] Resolve creation-scene FileDataIDs from `ChrRaces.CreateScreenFileDataID`, including Alliance, Horde and neutral Pandaren; keep the selectable roster unchanged.
- [ ] Render all three original scene models with their authored textures, animation and lights instead of the substitute grass plane.
- [ ] Do not add the old preview directional sun or manufacture an unused procedural sky map; retain the scene ambient color and authored point lights. Bevy light-unit calibration is not exact Retail shading parity.
- [x] Start race/class selection in the authored full-body framing. In Customize, ease the camera aim and distance to the selected `ChrCustomizationCategory` zoom and distance offset for the preview's `ChrModel`; Face/Hair frame the head, including the hair, not the body center. Opening an option in the same category does not retarget. Rotate, manual zoom and reset remain available; reset returns to the selected category's shot.
- [ ] Replace scenes on mapped-scene changes without retaining old geometry/lights; release scene descendants on exit and reuse the backdrop for races sharing it.

### Customization

- [x] Present available options by authored category/order, including eye color and applicable race-specific options instead of a fixed five-row UI.
- [x] Derive displayed values, labels and swatches from the same class-filtered choices; preserve authored split colors and option/choice IDs.
- [x] Keep six existing core selectors canonical for their original options; additional option/choice pairs must not independently control those same options.
- [x] Preserve additional selections through preview, serialized creation, persistence and roster reload, including upgrades of existing stored characters.
- [x] Race, class, body-type and category changes keep supported selections and preview output coherent; skin/face compatibility is retained.
- [x] Support the dropdown and two-choice checkbox control types present in local data. Unsupported control types are explained rather than represented by inert controls.
- [x] Keep supported appearance effects selectable when a choice also contains unimplemented effects; show a partial-support notice. Disable unsupported-only choices explicitly.
- [x] Apply the selected `ChrCustomizationBoneSet` on the displayed player model when its model FDID and related-choice condition match and its `.bone` FDID belongs to the rig. Changing Face replaces the old shape without moving the preview camera or dropping the selected materials. Ordinary animation must preserve the selected shape. Do not show partial support for a fully supported Face category.
- [x] Preserve the selected facial shape when rendering the saved character in character select and as the local player in the world. The private-server fixture checks Human male choice 20 and Tauren male choice 1074 in both scenes.
- [x] Offer only choices whose `ChrCustomizationReq` allows a new character of the selected race and class: ReqType bit 0 set, ClassMask and RaceMask matching, and no achievement, quest or item-appearance unlock. NPC (ReqType 2) and transmog (ReqType 4) choices are never offered. Hide options that have no offered choices.
- [x] Every selection, stepper, randomize and normalize result satisfies `ChrCustomizationReqChoice`. The picked choice is kept and the options it depends on, or that depend on it, are repaired.
- [x] The rendered body matches the selected skin swatch. BlendMode 4/6/7 layers tint and BlendMode 9 blends by source alpha; only TextureType 1 layers compose the body atlas.

### Creation flow

- [ ] Render name-entry text at the Retail `NumberFont_Shadow_Large` Roman size: Arial Narrow, 20 logical pixels. Keep allowed 12-letter names within the unchanged field and preserve input/caret behavior.

- [x] Preserve typed names through category/popup updates and Back/Next navigation; retain focus and error presentation where applicable.
- [x] Escape invokes Back: Customize returns to race/class selection, even with a populated name field focused, and race/class returns to character select. A held key does not skip both steps. Retail `Blizzard_CharacterCreate.lua` binds both `CharacterCreateMixin:OnKeyDown` and `CharacterCreateEditBoxMixin:OnEscapePressed` to `NavBack`.
- [x] Show inline name validation errors in the Retail name-status type: Roman `GameFontNormalMed2` (Friz Quadrata, 14 logical pixels and black shadow), red, bottom-left to the status icon's top-right. Keep the error visible without hover. The customization support notice uses the same type at its existing anchor.
- [x] Place a distinct Randomize Name dice control immediately left of the name editbox. Load the build-pinned authored NameGen catalog once; preserve Retail rows and add only Forever 1.60.1.70205 race 95/96 first-name rows (`NameType=0`) for each authored body type. Never offer surnames (`NameType=1`) or borrow names from another Skyborne race/body type. The maintained export must retain NameType and source/layout/schema provenance; both Retail and Forever CSVs are required. Select only names for the selected race and body type, mapping existing Pandaren faction IDs 25/26 to neutral ID 24. Exclude names rejected by the existing 2–12 ASCII-letter creation validation, never truncate or synthesize. Repeated clicks change the name where another candidate exists, updating both draft and editbox without altering appearance, category, popup, navigation or submitting a character. Missing/invalid catalog or empty race/body-type group disables the control; forced selection reports an error.
- [x] Transmit the complete supported appearance through the existing creation path and preserve it after server storage/reopen and roster loading.

## How it works

- [Character creation](../wiki/systems/character-creation.md)
- [UI system](../wiki/systems/ui-system.md)
- [Asset pipeline](../wiki/systems/asset-pipeline.md)

## Implementation inventory

- `godot/ui-model/src/ui/screens/char_create_component/` — reference views, actions, layout and view models.
- `src/scenes/char_create/` — input, catalog/view bridge, authored name catalog and draft, preview and masked-icon integration.
- `src/rendering/character/{customization_data,customization_cache,appearance_options,character_customization}.rs` — legacy catalog/cache, disjoint selections and material/geoset application.
- `godot/core/src/rendering/character/{customization_cache,customization_catalog}.rs` — product-local bone-set DB2 rows and related-choice restrictions. `godot/core/src/asset/m2_bone_set.rs` — authored bone-set transforms. `godot/rust/src/assets/player_bone_set.rs` and `godot/rust/src/animation/billboard.rs` — resolve the selected asset and apply it to this rig.
- `src/ui/character_creation_icons.rs` — cached authored-alpha-mask composition.
- `../shared-protocol/src/components.rs`, `../game-server/crates/server/src/character_data.rs` — appearance payload and stored-data upgrades.
- `../ui-toolkit/core/src/atlas.rs` (DB2 atlas tables, project art), `../ui-toolkit/core/src/attrs.rs` — atlas identities/crops and authored hit insets.

## Tests asserting this spec

- `godot/core/tests/unit/customization_bone_set_tests.rs` — real Retail DB2, M2, SKEL and `.bone` selection and deformation, including a conditional Orc pose and the Human and Tauren faces.
- `godot/tests/character_create_face_bones.gd` — offline Forever creation checks both face overrides, switches back and advances the animation; optional matched full-frame output.
- `godot/tests/face_bones_roster_world.gd` — checks the authored joint offset on the roster rig and the local player rig backed by a private server.
- `godot/tests/character_create_escape.gd` — native Escape key events exercise both creation steps, including the focused name edit box, draft preservation and repeat suppression.
- `godot/tests/character_create_status.gd` — actual offline creation validation checks the native name message, font size, color, shadow and icon anchor in the Forever skin.
- `godot/rust/src/scenes/char_create/camera_orbit.rs` and `godot/tests/character_create_camera.gd` — selected-category camera endpoints, eased aim/distance, and offline two-race capture.
- `godot/rust/src/scenes/char_create/name_catalog_fixture_tests.rs` — all four Forever race/body-type groups, first-name-only selection, unchanged Retail/Pandaren candidates, existing validation, no fabricated results and explicit missing/malformed overlay errors.
- `scripts/tests/test_export_forever_names.py` — pinned local WDC5 NameGen decoding, complete five-column export, source/DBD/CSV provenance, Retail preservation and corrupt-source rejection. [Provisioning](../test-assets.md#authored-character-names).

- `godot/tests/charcreate_skyborne_flow.gd` — four offline native variants, exact offered catalog option IDs with NPC Eye Style excluded, raw 18/19 coverage, body/material/canvas checks, independent atlas RGB crop, live bone motion and preview-only pixel controls.
- `scripts/tests/charcreate_skyborne.py` — offscreen cage runner with saved actual Godot exit code and captures under `data/diagnostics/skyborne-charcreate/`; run through `scripts/agent/agent-run skyborne-charcreate` after the desktop helper exports the native extension.

- `godot/ui-model/src/scenes/char_create/data.rs` — Skyborne roster, factions, defaults, class lists and icon atlas.
- `godot/core/src/player_model_data.rs` — Skyborne fixture and real imported body chains.
- `godot/core/tests/unit/customization_catalog_cache_tests.rs` — Forever catalog/layout/compositor and selected collection-row validation.

- `godot/ui-model/src/ui/screens/char_create_component/mod_tests.rs` — reference geometry, popup insets, content-dependent columns, swatch/outline placement, dropdown nine-slice projection, hit areas, choice identity, disabled controls and popup/name stability.
- `tests/unit/charcreate_button_background_tests.rs` — child-art controls project no default root image; Mirror icon tab projects authored pixels without a permanent caption; circular hover artwork has native geometry/pixel regressions.
- `godot/rust/src/ui/button_style_tests.rs` — every character-creation push button projects the same skin sources/crops as character select's Back button in normal, hover, pressed and disabled states; navigation labels share its text font and state colors.
- `tests/unit/{char_create_tests,char_create_shared_tests,char_create_response_tests,character_customization_tests}.rs` — selection, request loopback, response and render-effect behavior.
- `src/scenes/char_create/{name_catalog_tests,name_action_tests}.rs` and `godot/ui-model/src/ui/screens/char_create_component/name_button_tests.rs` — real authored race/body-type coverage, validation, distinct action, native placement, missing data, draft/editbox preservation.
- `src/scenes/char_create/{scene_tests,scene_tests_runtime,neutral_capture_tests}.rs` — authored backdrop lighting/material boundaries, camera/preview presentation, neutral loader-only capture and native mouse-input scheduling.
- `tests/unit/{customization_data_tests,customization_catalog_cache_tests}.rs` — catalog fidelity, filtering, stale-schema autoload and real local-data loading.
- `godot/rust/src/char_create/tests.rs` — real-catalog Human skin eligibility, a rejected Death Knight skin for a warrior, the reported skin 4978/face 27 combination, and a sweep over races 1/2/3/4/10/22 × sex × class checking requirements, randomize and select-any-choice ReqChoice validity.
- `godot/ui-model/src/scenes/char_create/data.rs` tests: CharBaseInfo gates of the new classes, Dracthyr factions and default class, Retail class order. `godot/ui-model/tests/char_create.rs` `race_columns_end_above_the_navigation_buttons_at_720p`. `godot/rust/src/char_create/tests.rs`: Demon Hunter class choices and the Dracthyr dragon-form options.
- `godot/tests/new_class_live.gd` (live, private server): creates a character through the real screens, enters the world, then casts at a Training Dummy.
- `godot/rust/src/assets/player.rs` `swatch_tests`, `godot/core/tests/char_texture_data.rs` — rendered body chromaticity against every offered skin swatch (Human, Orc, Dwarf, Night Elf, Blood Elf), and exact blend-mode and non-body-layer bytes.
- `src/ui/character_creation_icons.rs` — decoded pixel/mask/cache/error regressions.
- Shared/server appearance tests — wire roundtrips, six historical storage schemas, temporary-database reopen and login roster preservation.
- `debug/character-create.js` — real offline controls, eyes/ears, name entry, camera actions and Back/Next, without character submission.

## Scoped visual verification — 2026-09-22

Reported control/background corrections have native-layer, decoded-asset, interaction and inspected runtime evidence. Final one-column and four-column captures show filled swatches, selected outlines, readable labels and background coverage. Independent checks pass for authored slicing, repeated screen sync and fractional-scale navigation. Evidence: `data/diagnostics/charcreate-button-style-20260922/completion-report.md` and `independent-dropdown-slice-report.md`. Runtime logs retain unrelated local-CASC character-texture misses; this is not full 3D-preview acceptance.

## Known gaps (current cycle)

- [ ] The installed Forever `1.60.1.70205` export has no `ChrCustomizationBoneSet` table. The Skyborne Face effects remain explicitly unsupported until that product's own data is available; do not join them to Retail rows.
Closed-value centering and authored circular hover sizes passed independent native pointer/pixel/geometry/input checks and inspected owned-window captures on 2026-09-23. Evidence: `data/diagnostics/charcreate-hover-select-20260922/completion-report.md`; popup styling and hit areas are unchanged.

- [ ] Inspect a new GUI capture after the authored-creation lighting revision. Existing scoped RED/GREEN evidence in `data/diagnostics/charcreate-authored-scenes-20260923/` covers the removed 8,000-lux fill, unbound/removed procedural map, ambient conversion, diffuse backdrop materials, presentation scale/distance, and neutral loader-only GPU capture; it is not final three-backdrop visual acceptance.
- [ ] Pixel-perfect Retail visual parity has not been established. The contracts above are source-, layout- and native-layer-tested; no uninspected screenshot comparison or pixel-parity claim is made. Native additive glow, tooltip/hold-repeat details and unsupported effect families are not claimed complete.
- [ ] Account unlocks (achievement, quest, item appearance) cannot be evaluated locally, so those choices are treated as locked. Visibility requirements are not interpreted, and ineligible-but-selectable choices have no distinct colour.
- [x] Filtering changes only what is offered. Stored core selector indices keep addressing the authored list, with the original Night Elf/Blood Elf face split and the faces it hid appended. Dev-roster appearances (Theron, Elara, Fbcamera) resolve to their original choice IDs.
- [ ] Conditional models, voice, animation kits and other unimplemented effects remain unsupported or partial, as shown by the controls.
- [ ] Slider type 2 has no records in the local option data and is not implemented; types 0/1 are the supported contract for this data set.
- [ ] The local install reports build `12.1.0.69875`; independent version provenance of the extracted Interface source is unconfirmed. The local files themselves are the chosen reference.

## New classes live run — 2026-09-30

`godot/tests/new_class_live.gd` exited 0 three times on private UDP 5100 (game-server `newclasses`), one run per class:

- Human Monk `Fbmonktwo`: level 1 in Northshire; Tiger Palm hit.
- Night Elf Demon Hunter `Fbhavoc`: level 8 in Shadowglen; Demon's Bite left 25/100 Fury.
- Dracthyr Evoker `Fbscales`: level 10, Devastation, at the Stormwind flight master; Living Flame dealt 180 damage and cost 93 mana.

Each character was teleported next to a Northshire Training Dummy before casting. Captures are in `data/diagnostics/newclasses-2026-09-30/`.

Gaps found in this run, and what became of them:
- [x] Demon Hunter blindfolds render with their type-9 texture (ChrCustomizationMaterial 104975/104978 → TextureFileData 7758295/7758292, wago 12.1.0.69933). Linen was checked in a zoomed capture: `fblinen-4-12-0-customize-zoom.png`.
- [x] The Demon Hunter body rendered black above the waist. Cause: the customization cache mapped each MaterialResourcesID to its last TextureFileData row. For the tattoo color materials that is the opaque, near-black UsageType 2 companion (237560 → 1305213), not the UsageType 0 texture 1284994. Only UsageType 0 rows are mapped now (wow.export `DBCharacterCustomization._initialize`), with cache schema 4. Capture: `fbskintwo-4-12-0-race-class.png`.
- [x] Dracthyr wings rendered white. Cause: only the body atlas (type 1), hair (6) and eyes (19) were composited, so the dragon model's types 7, 9, 10, 20, 25 and 26 had no texture. Each layout texture type is now composited from its own layers on its ChrModelMaterial canvas (wow.export `apply_customization_textures`). ChrModelMaterial is exported from local CASC into the char_texture cache (`model_materials`). Capture: `fbwings-52-13-0-race-class.png`.
- [x] Dracthyr create a visage form (ChrRaces 75 Alliance / 76 Horde, their `UnalteredVisualRaceID`; ChrModel 127/128) beside the dragon form, in `CharacterAppearance.visage` (shared-protocol branch `visage`). In Customize, two AlteredForms buttons at Retail's TOPRIGHT -41,-37 anchor (79 px, 18 px apart, `raceicon128-dracthyr-*` / `-dracthyrvisage-*` icons, Blizzard_CharacterCustomize.xml:19-31, 88-95) switch which form is edited and previewed (`SetViewingAlteredForm`); the body-type buttons sit to their left. The create request carries the dragon form with the visage beside it. Races 75/76 have no PlayableRaceBit, so the visage options' ChrCustomizationReq rows are checked against the Dracthyr race (TrinityCore `DB2Manager` registers alt-form options under the parent race, DB2Stores.cpp `parentRaces`). Live: `fbvisagetwo-52-13-0-visage.png`, `-dragon.png`. Not yet: the in-world Visage form swap (a spell/aura) and the Bevy client preview.
- [x] "Demon Hunter" overflowed its class label. It now uses Retail `ClassName`: GameFontNormalMed2 (Friz Quadrata 13, SharedXML Fonts.xml SystemFont_Med2) in an 85×50 word-wrapping box, scaled with the button (Blizzard_CharacterCreate.xml:72-77). `godot/tests/character_create_ui.gd` asserts two lines within 85 px.
- [x] Cross-map teleport logged `Node3D::upcast_ref ... after it has been freed` panics. Cause: held aura kit models are children of their unit's attachment nodes, so the far teleport's despawn freed them, and `sync_auras` then ended the aura and played the end clip on the freed node before `advance` pruned it. `SpellEffects::forget_freed_effects` now drops those effects first. `scripts/agent/cross-map-teleport.sh` with `godot/tests/cross_map_teleport.gd` reproduced the panic before the fix, and passed after it in both directions (map 1 ↔ 0).
- [x] Kul Tiran (32), Earthen (84 Horde, 85 Alliance) and Haranir (86 Alliance, 91 Horde) are offered with their CharBaseInfo classes and models. Earthen and Haranir icons are `raceicon128-*-male` crops of atlas 897 (FDID 1662186), masked like the other portraits. Kul Tiran uses `achievement_alliedrace_kultiranhuman`. Capture: `fbroots-91-10-0-race-class.png`, a Haranir Monk that entered Orgrimmar and cast Tiger Palm.

## Customization data refresh — 2026-09-30

`scripts/export_db2_csv.py` re-exported ChrCustomizationElement, ChrCustomizationMaterial, ChrCustomizationSkinnedModel (new) and ChrModelTextureLayer from local CASC (build 12.1.0.69933 layouts). The previous CSVs were dated 2026-03-12 and lacked the 12.x Demon Hunter rows. The delta is +360/-35 elements, +68/-24 materials and +12 layers. The old files and caches are in `data/pre-12x-customization-20260930/`. `data/cache/customization.sqlite` is now schema 4 (it maps only TextureFileData UsageType 0 rows), with `elements.skinned_model_id` and `skinned_models`. ChrCustomizationChoice and ChrCustomizationOption were not refreshed, so choices added in 12.x without a local Choice row (for example 62817) are not offered.

## Out of scope

Unrelated game systems and replacement of `rsx!`/`Screen` authoring.
