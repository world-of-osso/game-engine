# Rare vignettes and target classification

Verified 2026-10-09 against imported server world.db, local CASC and Retail Mainline UI. A rare classification does not create a minimap vignette. The earlier Forever classification overlay is superseded by the 2026-10-31 correction below.

## Classification and vignette are independent

The server reads `content_creature_template.rank` and replicates `CreatureClassification` (`game-server/crates/server/src/world_data.rs`, `zones.rs:228`). Among spawned primary-template IDs, rank2 has91 entries/172 spawns and rank4 has224/285; dungeon maps contribute alongside maps0/1/530/571. All315 have `tdb_creature_template.VignetteID=0`. TDB Classification differs from content rank for64 IDs; this investigation reports those differences without changing either source.

Creature vignettes require the server-side TDB `VignetteID` joined to a real Vignette row. Engine `godot/rust/src/vignettes.rs` requires replicated `UnitVignette` and Position; minimap.rs:439-440 draws only those sightings with `on_minimap()`. Ordinary target/tracking blips are separate, not rare skulls. Retail's generated `VignetteInfoDocumentation.lua` defines `C_VignetteInfo.GetVignettes`, `GetVignetteInfo` and `onMinimap`; world-map `VignetteDataProvider.lua:114-144` consumes actual vignette GUIDs rather than inferring them from classification. Minimap markers are native client behavior, not a classification loop in Mainline Minimap.lua.

A name join would assign the wrong creatures: Ruul2602 has no vignette, while Ruul142683 has3216; Singer2600 has none, while Singer142690 has3217. The other shared names likewise belong to distinct newer IDs. Never copy these assignments to older IDs.

Local CASC Creature FDID841631/layout6E14C900 has23,031 readable IDs but none of these315;48 encrypted records were skipped, so no DB2 rank agreement was asserted. Local Vignette FDID892861/layout1A5A691B decodes7,226 IDs including copies, exactly matching all imported IDs and Flags. Neither table defines a creature-to-vignette foreign key. TrinityCore a352b1fa's DB2Structure.h contains only VignetteEntry itself, not another creature mapping. No missing vignette import was reproduced. Wowhead and wago page fetches:0.

## Forever target classification correction (2026-10-31)

The earlier Forever overlay below reused the Retail portrait anchor on a portraitless 240×60 FlareUI bar, placing the dragon over the target name. FlareUI `Modules/UnitFrames.lua:107-108,278-295` hides the Blizzard target frame; `:354-373` shows classification as level suffixes `+`, `R`, or `R+`, with difficulty colour, and no dragon or star. Forever target and focus now use those suffixes. Boss and party renderers do not use the target classification-art helper. Retail's portrait anchor and atlas are not a placement reference for this Forever bar.

## Target-frame classification regression — 2026-11-12 to 2026-11-13

VERIFIED, REGRESSION: Commit `a82f0fb70` was titled `Draw target classification art on Forever` and passed `classification_art` into the Forever target branch. This change intentionally targeted Forever, not Modern; Modern already drew the art from `target_frame_contents`.

VERIFIED, TEMPLATE: The Forever FlareUI target is a portraitless 240×60 bar (`godot/ui-model/src/ui/screens/inworld_unit_frames_flare.rs:1-5,77-84`; FlareUI `Modules/UnitFrames.lua:107-108,278-295,354-373`). Retail Mainline's target template is 232×100 with a portrait and `BossPortraitFrameTexture` anchored TOPRIGHT (`~/.cache/wow-ui-sim/blizzard-ui/wowforever/AddOns/Blizzard_UnitFrame/Mainline/TargetFrame.xml:52-94`; `TargetFrame.lua:422-427`). Reusing that Retail geometry on the FlareUI bar caused the overlap.

VERIFIED, STATE: The pre-fix native 1920×1080 UI fixture placed the Forever dragon at local `(121,8)`, size100×100, in both alive and dead states; the 240×60 frame itself did not move. The text-region pixel diff from hiding the dragon was0 alive and1,429 dead. The Modern dragon remained at `(141,8)`, size80×79, with0 text-region differences alive or dead. INFERRED: the zero-width dead health fill exposes the separately drawn dragon over the name; it does not move the art (`inworld_unit_frames_flare.rs:347-367,397-398`).

VERIFIED, FIX: Forever again passes no classification art to its FlareUI target frame and retains `+`, `R`, and `R+` level suffixes (`inworld_unit_frames_component.rs:445-461`; `inworld_unit_frames_flare.rs:424-428`). Modern continues to draw Retail classification art in `target_frame_contents` (`inworld_unit_frames_component.rs:485-493`).

VERIFIED, PROOF: `target_classification::` passed4/4 through `scripts/engine-build.py`; its state matrix checks Forever's four classifications alive/dead, and Modern's gold/silver dragon or rare star anchors alive/dead. The offline native capture is a synthetic UI state, not Windows PROD target-acquisition proof. Before/after full-frame PNGs and 3× nearest-neighbour crops are under `/syncthing/AgentShared/2026-11-13/target-elite/`; the dead Forever overlap falls from1,429 pixels to0. Modern before/after captures are byte-identical. The pixel count compares the rendered state with a same-state dragon-hidden image; it is not a Retail-atlas-wide diff. See the evidence report in that directory.

## Earlier Forever target classification gap

Native run1 selected real Ruul2602 on grounded terrain but found no classification controls: `target_frame` returned the Forever frame before calling `classification_art`. The target already carries its full UnitFrameState into `FlareUnit.aura_state`, so its existing overlay can draw the shared classification elements without adding state plumbing or changing non-target frames.

Mainline `TargetFrame.lua:437-445` shows a silver dragon only for rareelite and gold for elite; `:459-462` shows a star for rare/rareelite. Forever1.60.1.69913 UiTextureAtlas tables contain set1 gold/silver dragon members on FDID8244541 (1x) and8244544 (2x). Atlas names are `UI-HUD-UnitFrame-Target-PortraitOn-Boss-Gold` and `ui-hud-unitframe-target-portraiton-boss-rare-silver`. `UI-HUD-UnitFrame-Target-PortraitOn-Boss-Rare-Star` has no set1 member and uses Retail set0 sheets4703659/4703662 through the existing skin resolver. No generated or recolored art was added. The shared classification helper retains Retail target-relative anchors and authored atlas sizes.

## Proof and limits

Three Forever registry tests reproduced missing star/dragon controls (REDf314d1b52, exit101). Correctionea8a275bf passed all31 tests across target_classification, unit_frame_atlas, forever_flare_frames, forever_unit_reference and unit_dead_text through the locked helper (exit0); changed Rust files passed rustfmt check. Registry/atlas proof is not native pixel proof. Native run2 before the fix captured Modern Ruul with silver dragon/star, one ordinary target blip and zero vignettes. Both requested PNG paths contain the same native frame. Original run3 Brack520 could not be selected via the fixture's pick-box-centre probe despite grounded staging. That original three-run budget ended without rank4 or post-fix Forever native proof; the follow-up below closes those capture gaps.

## Brack native selection and follow-up captures

Verified 2026-10-09 on engine `2ab07249d` (includes landed classification fix `2e1978a70`) and a freshly built server master `b1aedb6`. The original fixture's `unit_point()` probes only the animation-extent pick-box centre. The native picker treats that box as broad phase and requires a visible posed triangle, so its centre is not a guaranteed clickable model point.

On real Brack entity4294958857/display652, the centre probe returned null at screen(832.8577,409.9912), while a surface probe at(840.04,598.2947) returned the actual serverID in the same scene. Subsequent native mouse selection reached that same target and authoritative `server_target`; Modern reproduced null centre then successful surface selection. The box is about6.719×6.719×4.665, centred atY12.554 while Brack's origin isY8.410. This is a fixture aim-point failure, not evidence of a selectable/faction/LOS/distance or client/server selection bug. No product selection patch was made.

Both player stages were resampled before launches: Brack(-11367.5,1805.14) ground7.999927, stage8.999927; Ruul(-837.75,-1780.51) ground42.146241, stage43.146241; no holes or overlapping WMO bounds. Original Brack spawn ground8.159708 is below itsZ8.41029, not an invalid below-ground fixture. The follow-up searches the projected box for a **real native triangle hit**, then sends mouse input; it never injects a target or classification.

Three native launches total: launch1 had a runner environment-configuration error and was stopped by owned PIDs; launch2 captured Forever Brack rank4, then admin-teleported the owned player to validated Ruul terrain and captured rank2 in the same client; launch3 captured Modern Brack rank4. All three requested PNGs exist under `/syncthing/AgentShared/2026-10-09/rares/`: `forever-rare.png`, `forever-rare-elite.png`, `modern-rare.png`. ffmpeg downscales960/1280 were inspected: Forever rareelite shows the silver dragon/star; plain rare shows the star and no dragon in both skins, as Mainline requires. No ordinary-elite/gold-dragon native capture was requested or claimed.

Evidence: `data/diagnostics/rares2-2026-10-09/{run2.log,run3.log,staging-proof.json,retail-classification-source.txt,screenshots.json}`. Engine/CLI and server helper builds exited0; diagnostic fixture parse exited0. Native captures prove classification pixels, not a clean overall runtime: Modern logged Brack's missing equipment attachment30, without preventing successful selection/capture; inherited asset/server warnings remain. Owned processes/slice stopped, no UDP5530 listener remains. No additional run, data/.uid commit, merge or shared-realm change.

## Sources

- Local Retail UI: `~/.cache/wow-ui-sim/blizzard-ui/retail/AddOns/Blizzard_UnitFrame/Mainline/TargetFrame.lua`, `Blizzard_APIDocumentationGenerated/VignetteInfoDocumentation.lua`, `Blizzard_SharedMapDataProviders/VignetteDataProvider.lua`.
- Local CASC extracted DB2 and exact atlas/member rows: `data/diagnostics/rares-2026-10-09/` (untracked evidence).
- `game-server/crates/server/src/{vignettes,world_data,zones}.rs`; imported `game-server/data/world.db`.
- [HUD preset contract](../../specs/hud-edit-mode.md); `godot/ui-model/src/ui/screens/inworld_unit_frames_{component,flare,art}.rs`.
- [Classification model tests](../../../godot/ui-model/tests/target_classification.rs) and [native capture fixture](../../../godot/tests/target_classification_art.gd) — alive/dead state coverage and rendered pixel evidence.
- Primary schemas cached in diagnostics: WoWDBDefs Creature/Vignette definitions and TrinityCore a352b1fa DB2Structure.h/DBCEnums.h.

## See Also

- [[minimap]] — ordinary blips and vignette rendering.
- [[native-hud-edit-mode]] — selected preset and skin ownership.
