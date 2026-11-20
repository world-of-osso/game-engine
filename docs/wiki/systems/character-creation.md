# Character Creation

Character creation is registry-authored `rsx!` UI over a 3D preview. The selected local Retail Interface files are a layout/control reference, not proof of complete API or unlock parity.

## Current architecture

- `CharacterAppearance` retains `sex` and six core index selectors. Additional non-core choices are ordered `(option_id, choice_id)` pairs; the core selector remains the only authority for its option.
- The local customization cache imports authored option/category IDs, labels, ordering, icon element IDs, UI type, signed swatches, requirement IDs and choice effect metadata. Cache freshness is version- and source-aware; it rebuilds through the importer rather than requiring manual cache deletion.
- Eligibility comes from build-pinned `data/ChrCustomizationReq.csv` and `data/ChrCustomizationReqChoice.csv`, which are loaded beside the cache. `offered_choices` lists only choices whose option and choice requirements allow a new character of the race/class and whose required-choice groups can be met. Stored core indices still address `choices_for_option`, the unchanged authored list. The shared reducer keeps a picked choice and repairs other options to satisfy `ChrCustomizationReqChoice`; randomize and normalize repair the same way. Rules, evidence and limits are in [invalid customization combos](../investigations/charcreate-invalid-customization-combos.md).
- The engine exposes 1,147 options in 59 categories from the local data. This is catalog coverage, not proof that every effect can render. A choice with supported material/geoset effects plus unsupported metadata remains selectable and its category shows a partial-support notice; an unsupported-only choice stays disabled rather than inert.
- Existing material/geoset rendering resolves one effective selected-choice set: core selectors plus disjoint additional pairs. This preserves working partial effects such as face materials while keeping unsupported effects explicit.
- Local Retail XML establishes the intended race/class grid, bottom navigation, category tabs, options column, camera controls, dropdown/checkbox behavior and authored control dimensions. Installed build metadata reports `12.1.0.69875`; independent provenance of the extracted Interface files is not established.

## Persistence boundary

Shared protocol and server persistence preserve additional pairs through creation, redb reopen and login roster construction. Frozen historic bitcode schemas upgrade once to empty additional pairs; unknown bytes fail explicitly. This does not validate catalog eligibility server-side yet.

## Reference assets

Race/class icons and the customization atlas resolve through local CASC FileDataIDs. Build-pinned Wago DB2 CSV exports for `12.1.0.69875` establish the palette bounds on atlas 708 / FDID `1253496`: `charactercreate-customize-palette` is `[519,471..603,491]`; `-half` is `[729,471..813,491]`. Earlier CSV metadata instead selected a yellow ornament. Fresh local-CASC extraction matched the cached BLP byte-for-byte, so `ui-toolkit` `78c67e7` corrects metadata, not asset bytes. The matching slice-data export also gives `common-dropdown-c-bg` element 25590 asymmetric nine-slice margins 23/18/23/28. Engine `83490974` applies that `NineSlice` after either `Screen::sync` path; a whole-image stretch is incorrect. Native source-pixel RED/GREEN is `a55af09f`.

Dropdown rows follow local Retail `MenuStyle2` content insets (left 3, top 6, right 3, bottom 7). Single-column details occupy 116 pixels plus ResizeLayoutFrame padding for a 144-pixel row. Multi-column rows use 107 pixels for colors, 136 for names, and 70 for numeric choices; those widths determine column packing. A selectable color starts after the 25-pixel number field. Dual colors use half-palette then full-palette art, secondary-only colors occupy the first slot, and the selected 51×20 outline starts four pixels before that effective first swatch. Engine `4cfb538f`, `9761008e`, and `627cb5d6` implement these rules.

Closed dropdown `SelectionDetails` uses the same Retail `ResizeLayoutFrame` contract: its 144-pixel XML size is initial, then content is centered at 42 pixels for one effective swatch or 54 for dual swatches; named text is capped at 126. Engine `fa162861` applies this without moving the 150-pixel trigger or its input area. Circular controls follow `RingedMaskedButtonMixin:UpdateHighlightTexture`: checked hover matches `CheckedTexture`; unchecked hover matches the authored `Ring`. Engine `c022b454` authors those sizes; toolkit support and final rendered verification remain pending. Atlas crop and native-layout proof are not full rendered parity, and native additive glow remains unsupported.

## Customization data provenance

`scripts/refresh_customization_data.py` (2026-09-30) builds the customization CSVs in `data/` for 12.1.0.69933:
- ChrCustomizationElement, ChrCustomizationMaterial, ChrCustomizationSkinnedModel and ChrModelTextureLayer come from local CASC, via `scripts/export_db2_csv.py` and the WoWDBDefs layouts of that build.
- TextureFileData is the `wago.tools/db2/TextureFileData/csv?build=12.1.0.69933` export. The local install has no TextureFileData.db2: its encoding key 83eb4cdc… is in no `Data/data/*.idx` bucket of the active build.
- ChrCustomizationChoice, ChrCustomizationOption and the other customization CSVs remain the 2026-03-12 exports.
- Pre-refresh files are in `data/pre-12x-customization-20260930/`.
- `customization_cache_import` and `char_texture_cache_import` rebuild `data/cache/*.sqlite` from them (customization cache schema 4: TextureFileData UsageType 0 rows only).

Skinned models (`ChrCustomizationSkinnedModel`) attach a collection M2 bound to the character skeleton; see the [character-creation spec](../../specs/character-creation.md).

## Authored 3D preview backdrops

`ChrRaces.CreateScreenFileDataID` supplies the backdrop model: Alliance `623712`, Horde `623714`, and neutral Pandaren `623716`. Race 25 reuses Alliance and race 26 reuses Horde; neutral race 24 is loader-supported without adding an actor or changing the selectable roster.

The local-CASC cache currently contains the three `.m2` files with 12 `.skin` files and 101 referenced textures. Each backdrop parses camera snapshot zero and root attachment 0, then normalizes the attachment to preview origin while rotating its camera axis to `+Z`; the transformed eye/focus, FOV, near and far values seed the existing orbit camera. This is a first-key/static snapshot, not camera-track evaluation. Presentation `customize_scale` now scales the preview actor, and `camera_distance_offset` adjusts its authored default orbit distance; rotate, zoom, reset and face-focused controls remain intact. At `24fce090`, 30 scene tests passed (one ignored), covering mapped-scene replacement/exit cleanup and the authored camera/presentation lifecycle; `126ab4aa` changes only module ordering and independently passes `cargo check` plus scoped library formatting.

Backdrop ambient uses the authored type-0 M2 light color at time/sequence zero, converted to linear RGB. Its brightness is the reciprocal of Bevy's default camera exposure, preserving the authored dimensionless multiplier before Bevy's BRDF; the camera explicitly retains the same numeric default exposure. The generic 8,000-lux directional fill was removed. The procedural `SkyEnvMapHandle` was never bound to the character-creation camera and is no longer created, so it is not evidence of active IBL or a cause of washout. Backdrop point lights still use the ordinary static-M2 light-spawn pipeline. Backdrop-owned `StandardMaterial`s use `reflectance = 0` and `perceptual_roughness = 1`, matching the M2-effect/UI-model diffuse reference; other materials are unchanged. This approximates PBR/light units and does **not** claim exact WoW or Retail shading parity.

Focused RED/GREEN evidence covers removal of the extra directional light and unused procedural map, authored ambient conversion, backdrop diffuse material settings, presentation scale/distance application, and neutral loader-only GPU capture. See `data/diagnostics/charcreate-authored-scenes-20260923/`, including `neutral-diffuse-lighting-gpu.log`. The name-entry font is now Arial Narrow at 20 logical pixels; its focused glyph test passes at `24fce090`, while a native runtime dump confirms `Donagh` with cursor position 6 in the unchanged 300×38 field. A new GUI capture under the revised lighting and complete three-backdrop visual acceptance remain pending; unreliable visual-helper output is not acceptance or defect evidence, and this does not claim exact Retail parity.

## Native customization camera (2026-11-18)

**VERIFIED, source:** Installed Retail `12.1.5.70961` matches WoWDBDefs layouts `1605B68A` (`ChrCustomizationCategory`), `03FAB755` (`ChrModel`) and `A203BC29` (`ChrRaceXChrModel`). The category supplies `CameraZoomLevel` and `CameraDistanceOffset`, not a height column. `ChrModel` supplies `FaceCustomizationOffset[3]`, `CustomizeScale` and `CameraDistanceOffset`; it has no `CustomizeCamera` column. The running engine reads the existing `db2/active` export (`12.1.5.70448` in the verification slot), with the same Skyborne-only Forever 70205 model ownership as the appearance catalog.

In locally archived Retail `12.1.5.70783` (Blizzard UI cache `90803b8`), `Blizzard_CustomizationUI.lua:557–613` calls `UpdateCameraDistanceOffset` and `UpdateCameraMode` from category/subcategory selection. The latter forwards `cameraZoomLevel` through `Blizzard_CharacterCreate.lua:747–749` to `C_CharacterCreation.SetCameraZoomLevel`; `:523` requests zero zoom for race/class. The shared distance setter is a no-op in character creation in that Lua snapshot; BarberShop overrides it. The engine honors the category offset when authored, as its own data-driven framing contract. In the active export Human Hair Style (option 11) and Tauren Hair (671) belong to the respective Face rows (2 and 18), not separate Hair tabs. Both Face rows and the separate Hair row 4 request 100; Body row 1 requests 20; Markings row 5 requests 65.

**VERIFIED, root cause:** The Godot orbit ignored the selected category. Only an open dropdown with a recognized English/core `OptionType` changed its shot, and every recognized option aimed at the same fixed Y before model scale. The camera now uses the selected tab (including the first valid tab selected by layout), independent of dropdown names or visibility. It eases position and aim from the current pose, so switching tabs mid-transition does not reset the camera.

**INFERRED, framing math:** The adapter uses the backdrop M2 shot at zero and the preview model's scaled portrait anchor at full zoom, including headroom from the shared vertex pool of hair styles. It uses the three DB2 face offset components for dolly, lateral aim and eye rise. This is an engine-side interpretation of the authored values, not a claim about Retail's native camera interpolation. Blizzard's [character creation redesign](https://news.blizzard.com/en-us/article/23737992/shadowlands-an-inside-look-at-the-character-creation-ui-redesign) documents the customization zoom and the head/face grouping, and shows a full-body race/class view. The camera work matches that behavior, not Retail pixel composition or backdrop blur.

Sources: [ChrCustomizationCategory DBD](https://github.com/wowdev/WoWDBDefs/blob/master/definitions/ChrCustomizationCategory.dbd), [ChrModel DBD](https://github.com/wowdev/WoWDBDefs/blob/master/definitions/ChrModel.dbd), [ChrRaceXChrModel DBD](https://github.com/wowdev/WoWDBDefs/blob/master/definitions/ChrRaceXChrModel.dbd), [Blizzard customization glue](https://github.com/Gethe/wow-ui-source/blob/live/Interface/AddOns/Blizzard_CustomizationUI/Blizzard_CustomizationUI.lua).

**VERIFIED, offline native proof:** In the Forever skin at 1280×720, Human male aim height moved from 1.416 to 2.194 and camera Z from 9.535 to 2.412; Tauren male moved from 1.589 to 2.152 and Z from 11.175 to 4.732. The native fixture observed intermediate frames and a wider/lower shot at Tauren Markings 65 than at Face 100. Both long hairstyles are in frame. The six views and native log are in `AgentShared/2026-11-18/charcreate-zoom/`. This was a source and historical screenshot comparison, not a live Retail run.

## Native creation status (2026-11-18)

**VERIFIED, Retail source:** In `90803b8:retail/AddOns/Blizzard_CharacterCreate`, `Blizzard_CharacterCreate.xml:475–522` anchors the name error indicator 22 units to the right of the input. `Blizzard_CharacterCreate.lua:2094–2097,2145–2162` displays a red tooltip line with its bottom-left at the indicator's top-right. `Blizzard_CustomizationUI/Blizzard_CustomizationTemplates.xml:3–9` selects `GameFontNormalMed2`, resolved via `Blizzard_Fonts_Shared/Shared/{FontStyles.xml:251,Fonts.xml:328–336}` to 14-unit Friz Quadrata and black (1, −1) shadow. The native inline label uses that type and anchor without requiring hover; the offline fixture verified the empty-name error in the Forever skin. Retail `CHARACTER_CREATE_FAILURE` is a distinct post-submit dialog, not the name status: `Blizzard_StaticPopup_Glue/GlueDialog.xml:32` uses `UserScaledFontGlueNormalLarge` (18-unit Friz, normal outline, (2, −2) shadow), and `GlueDialog.lua:71` places the text 23 units below the centered container's top. This does not change the engine's inline handling of server errors.

The normal creation screen shows `CustomizationSupportNotice` if the selected tab offers any partially rendered choice. This is not a claim about the currently selected face. Before November 19, the importer counted all bone-set references as unsupported even if it rendered the Face materials.

## Retail Face bone sets (2026-11-19)

`customization-v6.sqlite` imports `ChrCustomizationBoneSet` from the same Retail export (`db2/active`) as the options, choices and elements. On a player model, only a selected element with a matching related choice (if specified) and `ModelFileDataID` can supply `BoneFileDataID`. For example, Human male choice 20 selects row 582, file 1054937; Tauren male choice 1074 selects row 260, file 1067023. Orc face 384 uses a different model and `.bone` for each of posture choices 438 and 439. The player builder then requires the file in the rig's `BFID` array. See [M2 bone-set format and native composition](../formats/m2-format.md#face-bone-set-companions).

Character creation, the roster and world players use the same builder. Each rig owns its selected override; the shared parsed model and skin inverse binds are not modified. The override goes through the existing exact affine bone pass after pose sampling or blending, so the offset remains independent of the idle or movement sequence. A fully supported category no longer shows the notice solely because its choices select bone sets. The Forever skin is an art choice, not a data-source switch.

**VERIFIED, offline preview:** The same Forever skin, Face camera and Stand key at 0 ms showed authored geometry changes for Human male (choices 20/21) and Tauren male (1074/1075). The old binary showed no joint offset and a partial-support notice in both categories. The new binary matched the four authored joint offsets within `2e-6`, cleared the notice, restored the first offset after switching back and retained each offset after 250 ms of animation. Full frames and matched 3× crops are in `AgentShared/2026-11-19/face-bone-sets/`. This is not an in-world or Retail pixel-parity check.

`godot/tests/face_bones_roster_world.gd` covers the separate saved-character path. Use [a private server](../../headless-live-run.md) and two disposable accounts with one unequipped male warrior each: `Facehuman` (race 1) and `Facetauren` (race 6). Admin `set-appearance NAME 0 0 0 0 0 0 0` stores Face index 0 for both, which the Retail catalog resolves to choice 20 or 1074 respectively. Pass `GODOT_TEST_SERVER`, `FACE_BONE_ACCOUNT`, `FACE_BONE_PASSWORD` and `FACE_BONE_RACE` (`human` or `tauren`) to the cage and launch the fixture with `-- --screen login`. After each draw it checks that a visible body mesh uses the rig, then reads the local joint offset on the roster and in the world after pressing Enter World. It frees the client and lets the renderer finish the next draw before quitting.

**VERIFIED, private-server run:** Both client processes exited 0 after the two render checks. On the roster and in the world, Human choice 20 had a local offset of about `(0, 0, -0.0060695)` at joint 52 and Tauren choice 1074 had `(0, 0, -0.01124536)` at joint 65. All four samples matched within `2e-6` and had visible body meshes bound to their rig. The two world runs and a fresh Forever creation run are in `AgentShared/2026-11-19/face-bone-sets/current-source-recheck/`. This is not a comparison with Retail pixels or a test of other races.

**VERIFIED, data boundary:** The installed Forever `1.60.1.70205` export does not have `ChrCustomizationBoneSet.csv`. Skyborne races 95 and 96 share model 218, Face option 9020 (sets 328–347), and model 219, Face option 9033 (sets 351–370). Those 40 references remain unsupported; the associated materials still render. NPC baked customization and non-bone conditional model selection are separate paths.

Sources: `db2/12.1.5.70448/receipt.json`, [ChrCustomizationBoneSet DBD](https://github.com/wowdev/WoWDBDefs/blob/master/definitions/ChrCustomizationBoneSet.dbd), [ChrCustomizationElement DBD](https://github.com/wowdev/WoWDBDefs/blob/master/definitions/ChrCustomizationElement.dbd), `godot/core/tests/unit/customization_bone_set_tests.rs`, `godot/tests/character_create_face_bones.gd`.

## Native creation Back navigation (2026-11-18)

**VERIFIED, Retail source:** In `90803b8:retail/AddOns/Blizzard_CharacterCreate`, `Blizzard_CharacterCreate.xml:518,638` wires the focused edit-box and creation-frame key handlers. `Blizzard_CharacterCreate.lua:356–359,2052–2054` sends Escape from both handlers to `NavBack` without a test for text in the edit box. `:583–610` returns from Customize to race/class and exits race/class to character select for standard creation. `Blizzard_GlueParent/Shared/GlueParentUtil.lua:29–43` separately handles Escape for an active glue modal.

**VERIFIED, native input:** The offline fixture injects pressed, released and repeat `InputEventKey` events. With a populated focused name, Escape returns to race/class and preserves the draft on re-entry. A repeat does not skip a step. Without edit focus, Escape returns to race/class, then a second press opens the roster.

## Skyborne branch — bounded native creation acceptance (2026-10-05)

The historical Bevy patch `36062772` is no longer the support boundary. Since `d5fdcae21`, the `skyborn` branch has a local Forever importer, native core model/customization overlay (`e4abfa89`), creation roster (`9dd52bc8`) and scoped collection lookup (`2d82554a`). The supplied branch history establishes implementation on this branch, not a merge into master.

Forever 70205 establishes races 95/96 and PlayableRaceBit 32/33 directly; the earlier Retail-placeholder inference and missing-root initialization blocker are superseded. [Forever data overlay](forever-data.md) owns source recovery, data layout, encrypted-record limits and remaining acquisition gaps. [Skyborne contract](../../specs/character-creation.md#skyborne-forever-160170205) records exact roster/model requirements.

The original [consumer ledger](../../../target/skyborne-proof-ledger.md) retains its 17 distinct core/body-chain/UI/layout proofs. The new [native ledger](../../../target/skyborne-charcreate-proof-ledger.md) records the offscreen acceptance at `61cbc456`: four race/body-type variants, child exit 0, engine errors 0 and no shutdown resource leaks. Targeted CPU regressions pass core 5/5 and native creation rules 1/1; probe/import-closure tests pass 2/2 and icon decoder tests retain 3/3 proof. This is offline creation-preview proof, not create/save/reload, world entry or Retail image parity.

`godot/tests/charcreate_skyborne_flow.gd`, run by `scripts/tests/charcreate_skyborne.py`, clicks the actual race/body-type controls and checks the live body source, visible geosets/materials, composed 2048×1024 body canvases, active catalog query, class selection and masked portrait RGB against atlas FDID 8200220. NPC-only Eye Style remains excluded: raw 18/19 options produce offered/UI counts 17/18. The native default-class reducer now selects Mage/Shaman on Skyborne race clicks (`023ba295`); catalog diagnostics register in the existing primary GameClient API block (`0e880545`).

| Race/body type | Visible geosets/materials | Live bones/changed poses | Attributed preview pixels |
|---|---|---|---|
| 95 male | 15/16 | 250/127 | 28586 |
| 95 female | 17/18 | 245/119 | 18158 |
| 96 male | 15/16 | 250/127 | 28062 |
| 96 female | 17/18 | 245/119 | 17942 |

All hide/restore controls had zero varying pixels. Four `race-{95,96}-sex-{0,1}.png` captures under `data/diagnostics/skyborne-charcreate/` were inspected: textured elf-like male/female bodies, visible hair/skin/undergarments and relaxed arms, not T-poses; faction selection and Mage/Shaman rings are visible against the authored camp backdrop. Gray/white scenery areas remain; two backdrop texture misses are logged. No player-body texture miss is logged.

### Skeleton, backdrop and shutdown boundaries

These body M2s contain MD21 inline bones/sequences, AFID/BFID and no SKID. `assets/player.rs` loads through `assets/creature.rs` and `assets/mod.rs`; `core::m2::parse_model_with_skeleton` uses the body's inline rig when no separate skeleton exists. It does not load ChrModel's 4690403/4690402 model references as SKEL. Live palette counts match body headers, and actual bone poses advance over 400 ms. This proves idle motion, not every external AFID clip or BFID behavior.

The original runtime RED retained a Human because the backdrop catalog read only Retail ChrRaces. `94d3b534` overlays only Forever races 95/96, both authored scene 8035354, while retaining Retail scene identities; its fixture also rejects a missing Forever race. The importer now follows that scene's recursive references. `fb7ad030`/`2f3071b1` reuse original local-CASC probe bytes only after matching the active build's root content key and record provenance in `data/db2/1.60.1.70205/assets.json`. Root plus 23 dependencies are cached; textures 8026862/8026864 and unused fourth skin 8035745 remain unavailable in local archives. No substitute or CDN retrieval was added; complete backdrop closure is unproved.

Shutdown RED logged 35 ObjectDB instances and 39 texture RIDs after the UI had loaded. UI font/file-texture thread-local caches were not in the MainLoop deinit hook, unlike M2 shaders/meshes. `61cbc456` clears those UI caches and closes texture workers before renderer shutdown; the four-variant process exits normally without resource-leak diagnostics. Cage protocol/V-Sync/GVFS warnings and an inherited unused WMO-group FDID compile warning remain, outside this bounded rendering proof.

## Known limits

- Achievement, quest and item-appearance unlocks are treated as locked, because a new character has no account collection data. Visibility requirement IDs are preserved but not interpreted. Ineligible-but-selectable choices have no distinct colour.
- Partial material/geoset output does not prove every element effect for that choice is rendered; unsupported-only choices remain disabled.
- Closed-value centering and circular hover sizing have independent native pointer/pixel/geometry/input proof and inspected owned-window captures. See `data/diagnostics/charcreate-hover-select-20260922/completion-report.md`; popup styling and hit areas remain unchanged.
- Final rendered dropdown comparison, additive swatch glow, and full Retail visual parity remain unproven. Nine-part background projection, opaque center, label ordering and idle-state dirty behavior have native coverage; runtime/final verification remains separate. Catalog/control integration, camera interaction and create/save/reload acceptance have separate evidence boundaries.

## Sources

- [character-creation spec](../../specs/character-creation.md) — product contract and gaps
- `https://wago.tools/db2/{UiTextureAtlas,UiTextureAtlasElement,UiTextureAtlasMember,UiTextureAtlasElementSliceData}/csv?build=12.1.0.69875` — build-pinned metadata exports saved under `data/diagnostics/charcreate-button-style-20260922/build-12.1.0.69875/`
- [UI system](ui-system.md) — registry/native UI and asset projection
- [character rendering](character-rendering.md) — material/geoset application
- [asset pipeline](asset-pipeline.md) — local CASC/FileDataID contract
- `src/scenes/char_create/{background,background_data,scene}.rs` — authored backdrop catalog, framing normalization, lighting/material conversion and scene ownership; 30 passing scene tests plus one ignored at `24fce090`
- `src/ui/screens/char_create_component/{char_create_widgets,name_button_tests}.rs` — 20-logical-pixel Arial Narrow name entry and focused glyph regression at `24fce090`
- `data/diagnostics/charcreate-authored-scenes-20260923/` — scoped RED/GREEN source, GPU and runtime evidence; `NameGen-12.1.0.69875.csv` is the pinned Wago acquisition input, while `data/NameGen.csv` is an untracked generated cache.
- `src/asset/m2_format/{m2_camera,m2_attach}.rs` — snapshot-zero camera and corrected root-attachment parsing
- [shared customization contract](../../../shared-protocol/docs/specs/character-customization.md) — appearance payload
- [server customization storage](../../../game-server/docs/specs/character-customization-storage.md) — historic persistence upgrade
- [Retail atlas contract](../../../ui-toolkit/docs/specs/character-creation-atlases.md) — bounded atlas metadata

## See Also

- [[forever-data]] — Skyborne overlay provenance and bounded proof

- [[ui-system]] — authored controls and native projection
- [[character-rendering]] — effective choice application
- [[asset-pipeline]] — FileDataID resolution
