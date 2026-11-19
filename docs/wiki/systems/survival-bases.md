# Survival bases (client)

How a survivor's bases reach the screen: the server's build list, claims and structures (shared-protocol `survival_wp10_messages.rs`, game-server WP10 `settlement/`) become a Retail-housing-style build mode, a placement preview in the world, cast-bar builds and a base panel with storage. The contract is [docs/specs/survival-bases-client.md](../../specs/survival-bases-client.md).

## Content

### Message path

`NetworkBridge` receives the nine server messages on the survival channel (`network/src/lib.rs`); `Account::receive_survival_bases` decodes them into `SurvivalBasesState` (ui-model), which keeps claims as the full set in view and structures as changes plus removals, the way the server publishes them. Requests leave through `Account::send_survival_base` on `SurvivalChannel`.

### Placement preview

The preview reuses the game-object model pipeline: `GameObjects::preview_visual(display_id)` asks the same `AssetLoader` placed objects use and returns a detached model (collision body freed, no pick area or emitters) once the model and its textures are published. The host hangs it under the client node at the WoW position converted `(x, z, -y)` and the same facing convention as placed objects (`facing + π/2`).

The client snaps the model for display but does not predict a verdict. The existing `SurvivalPlacementCheck` and the build start call the same server check, which includes bag supplies and server collision. A matching reply alone controls the instructions, tint and click. A changed pose or replicated input invalidates the reply, and a held pose is refreshed for changes such as a moving hull. The red and green overlay materials are shared and rebound only when the shown verdict changes.

The instruction cards follow `Blizzard_HouseEditorTemplates.xml` and `HouseEditorInstructionMixin:UpdateControl`: Number16Font, measured width plus 26, and the 40-unit `housing-hotkey-icon-key-9slice` background. The engine nine-slices the Retail card art (atlas 3667, FDID 7508739) instead of stretching its corners across long mouse-wheel text. The right edge stays 30 units from the viewport and the key labels are unwrapped and centered.

The toggle reuses `BaseHousingControlButtonTemplate`'s additive hover with the current icon at 0.5 alpha; enabled tiles use `Blizzard_HousingCatalogEntry.xml`'s additive default tile at 0.75. The toggle tooltip names the current action and appends the assigned `HOUSING_TOGGLEEDITOR` key. No default key is assigned.

The build drawer and the world preview share `build_tooltip`, through the native `GameTooltip`. Like Retail recipe reagent lines, short counts and unmet requirements use `RED_FONT_COLOR`; met ones use the highlight color. Unlike the Retail crafting total, Survival counts only bag stacks, not banks or equipped items.

### Roofs and heights (WP10b)

Roofs, the lean-to and the watchtower are ordinary structures with shapes (`SurvivalStructureShapes`, from game-server `data/structure_shapes.tsv`: GeoBox, scale, covers, deck, ladder). One set of rules in shared-protocol `survival_wp10b_messages.rs` serves every side: `SurvivalStructureShape::on_wall` puts a roof on a wall top (the preview's `survival_roof_placement`, the server's `survival_roof_at` accepts only those poses), `SurvivalCover::shelters` decides shelter on the server and draws the client's roof snow map, `on_deck` decides the server's lookout.

- Roof attachment uses an explicit native-model beam/eave point carried by `SurvivalRoofSnap::Out([x,y,z])` or `Along([x,y,z])`, scaled with the shape. VERIFIED (M2 5169960/SKIN 5344885): display 90529's canopy is horizontal (`|normal.z| >= 0.919` on its large faces), but its model includes posts down to z −0.3158. Anchoring that minimum to the wall raised the canopy instead of attaching it. The support is the rear-beam underside vertex `(−0.3263, −0.2774, 4.0670)`; at scale 0.8 its conservative canopy underside is 2.19 yd above ground on the Wood Wall. The cover rectangle uses canopy triangles, not the full model GeoBox. The native M2/SKIN fixture in `game_objects.rs` checks support, coverage and rendered axes; the model/object yaw corrections cancel, so no pitch correction is applied.
- The watchtower's deck is the model's authored collision. The server makes it ground with `ModeSolidObject` (its hull joins `LiveHulls` of its copy only); the client's game-object collision layer already carries it. The ladder is not walkable: climbing is a field work that ends in `mode_rules::move_within_copy` (a near teleport to the ladder's top or foot).
- The camera's ray excludes the own roofs' collision RIDs (`camera_passes`); roofs have no collision anyway (`GameObjectCollision(false)`), the watchtower does. The fade sets `GeometryInstance3D.transparency` on the model's meshes, which `m2.gdshader` folds into ALPHA without a material write. What hides the survivor is the structure's covers from their underside up, not its M2 bounds: a watchtower's bounds reach the ground, so the bounds faded it whenever the survivor stood at the ladder's foot (live run 4, 2026-11-16).
- The roof mask compares a fragment's (or a falling drop's) height with the highest cover underside over its texel: the ground, grass and anything lower stays bare and dry, the roof's own top stays snowed.

### Closed Folk kit rooms

`SurvivalBasesState` recomputes the interior faces on structure or shape updates. `survival_closed_room` finds four touching, same-level walls around a ceiling. The floor's top, the ceiling's underside and the walls' inward normals use the existing `wmo.gdshader` interior `retail_ambient` calculation (see [[wmo-retail-lighting]]). Individual kit WMOs have exterior groups rather than an authored room ambient volume, so `wmo::scene::bind_kit_room_ambient` supplies a chosen warm gamma-space colour in the same units as `wmo_interior_ambient`. The face mask leaves wall exteriors and uncapped roof tops on the existing outdoor direct-light and snow paths. It needs no new light node or screen tint. `GameObjects` binds on model attach and when a face mask changes.

Folk walls and doorway previews use shared-protocol’s Tiny Square grid (`RoomWmoData` 3). Collision-only butt joints left daylight through the bevelled posts. At 11 yd pitch the rendered corners meet and the original ceiling meshes meet over the shared wall’s origin. Kit floors and uncapped ceilings use their authored live WMO collision. The outside ladder preview and the server share `survival_roof_ladder`; the server reads the landing height from the uncapped ceiling's walkable WMO faces and uses the existing field-work cast. Lookout is still a watchtower-only effect.

The Human Simple gabled cap (`7420602`) uses the same LOD0 fit for preview, placed model, pick bounds and placement triangles. The fit centres the ridge midpoint, brings the lower gable faces to the wall line and shortens the ridge tips. The overall drawn footprint is 12.39 × 12.39 yd over the 11 yd cell. The eaves sit over the wall tops; the cap and ceiling below it do not support movement while capped.

### Room-kit client asset selection

The game server's `crates/server-survival/data/structures.tsv` owns the WMO roots and theme textures. `player_bundle.source_map` already ships the flat `data/models` and `data/textures` paths used by these WMOs. The client opens the first `MOHD.n_groups` GFIDs and draws the active batches' materials; additional GFID LODs and unused `MOMT` rows are not runtime requests. The ladder (`GameObjectDisplayInfo` 89479) uses the normal Retail M2 receipt and its build-scoped assets instead of the flat cache.

VERIFIED (local mapped release slice): the six roots, 11 base groups, 36 textures (including the three themes), seven scoped ladder files and the required model/listfile/DB2 metadata were selected and checked byte for byte from the v3 packs. E uses root `7420602` and base group `7420693`. The all-LOD scan separately found 18 absent alternate groups, including E's `7420696`, `7420698` and `7420705`, and 18 absent textures from unused material rows. This does not certify all authored LODs or the full client bundle. No publication was used. See [player bundle staging](../../specs/player-bundle.md).

### Canopy support live proof — 2026-11-16

VERIFIED, LIVE: `data/diagnostics/survival-wp10b-canopy-2026-11-16/shots/canopy-final-10yd.webp` and `crops/canopy-final-10yd-3x.png` show the wall, horizontal awning and survivor under it with the warmth tooltip. The orbit is 10 yd, yaw 45°, pitch −10°, at noon in rain. VERIFIED, BYTES: the survivor's native model point `(3.0, 1.2)` has a canopy triangle at z 3.85014; after the actual placement and scale, the roof is at world z 35.5863 above feet near z 33.3 (`position-proof.json`). The tooltip says `Shelter: +4.0 °C`; the client log has no shader compilation errors. The earlier high-slab retake is not visual acceptance evidence.

### Shipboard bases in Westfall

The repaired transport, its fixtures and its passengers share a hull coordinate frame. `GameObjects` interpolates between received sailing poses; it does not predict a new pose past the server's water checks. A `SurvivalBoatFixture` supplies the local position and orientation of each WP10 object. The build drawer names the ship instead of requesting a land stake; placement and storage still use WP10 requests and server validation. Repair uses the existing player cast bar; taking the helm uses the Retail `OverrideActionBar` wrapper from WP12.

VERIFIED (private live, November 18, 2026): on the aft stair, the centre floor ray hit a rail while an outer part of the survivor's ground footprint still rested on the deck. Dropping the hull frame there made an adjacent chest reject the survivor as too far away. The engine now checks the same ground footprint for Survival ship support, limits the extra samples to deck contact at foot height, and leaves the routed-transport rule unchanged. After the fix the survivor walked down the stair and could withdraw and redeposit cargo by mouse. After a private restart, the same hull and fixtures restored with 3 Rough Stone and 23 Simple Wood (49.0/100 kg).

### Authored sails and cabin lighting — November 18, 2026

- **VERIFIED (Retail art):** `GameObjectDisplayInfo` display 3015 names WMO 116317. Its only MODS row is `Set_$DefaultGlobal` (0, 134 placements). MODD #133 resolves through MODI slot 96 to `transportship_sails.m2` (FDID 200049). All four groups reference #133 in MODR. The repair uses that set on the moving hull; its M2s inherit the WMO transform rather than being placed in world space. This draw path is limited to `SURVIVAL_BOAT_ENTRY`.
- **VERIFIED (Retail 12.1.5.70448):** `OverrideSpellData` 931 supplies Full Speed Ahead! (249491), Hard to Port! (249489) and Hard to Starboard! (249490); their `SpellMisc.SpellIconFileDataID` values are 1126431, 450906 and 450908. It also supplies Mechanical chrome (534041). There are no reverse or anchor slots in that row. Survival uses the Retail Back icon (334375 → 450905) and Weighing Anchor icon (269646 → 1686581) for those controls.
- **VERIFIED (Forever UI tree):** the old purple strip is `ExperienceBar` (`PlayerXpUpdate`); `Keelwright 31%` is `PlayerFrameOverlay` with `PlayerName` and `PlayerHealthBarText`. The helmsman uses the OverrideActionBar speed bar and the Survival needs HUD. The standalone XP strip and player frame reappear after Leave. Retail `OverrideActionBar.lua::UpdateXpBar` lays out XP in the override bar, and `PlayerFrame.lua::PlayerFrame_UpdateArt` switches to vehicle art for vehicles with their own player frame.
- **VERIFIED (raw assets and captured camera):** the flat-looking band in the rejected cabin crop was textured WMO 116320 trim on a near beam. The nearest upper-centre ray hit triangle 641, MOMT 9 → `jlo_bbay_shiptrim_01.blp` (129162), about 0.27 yd from the camera. Ceiling panels use MOMT 4 → `jlo_bbay_ceiling.blp` (127160). Their Group 2 MOCV supplies warm baked light (the beam sample is about R119/G58/B8 before alpha fixup); the root MOHD ambient is black and there is no MAVG/MAVD. Keep the mesh on the shared WMO interior shader, and restore the missing lamps and fittings with their MODD interior light. Do not replace the texture or tint the cabin. Sources: WebWowViewerCpp `1a8cccbe` `wmoObject.cpp::{getDoodad,calculateAmbient}`, `wmoGroupGeom.cpp::fixColorVertexAlpha` and `wmoShader.frag.slang`.
- **VERIFIED (private Forever, 5876):** both sailing frames show the same reef offset by about 110 source pixels with the same orbit and heading; the rendered hull samples bracket 21.3–24.1 yd of travel. After anchoring, the survivor walked the aft stair and reopened the ship chest with 3 Rough Stone. See `data/diagnostics/survival-boats-2026-11-18/visual-live-5876/{retail-source-receipt,shore-offset-receipt,crop-receipt}.json` and `ship-source-audit.txt`. The earlier `live-5876/` crops are not the visual acceptance proof.

### Gotchas

- HUD canvases are laid out in UIParent units (`UiParent::for_viewport`: height 768), not window size ÷ `effective_ui_scale`. Using the latter put the instructions off-screen and the JS "screen centre" click off-centre in the first live run.
- A `ButtonFrameTemplate` window (`window_chrome`) needs the portrait `metal_frame` style registered on its registry; `show_viewport_screen` does not register it and the projection logs `Unconverted native frame decoration: <prefix>NineSlice` and shows nothing. Host such windows with `show_quest_window`.
- The server's settlement tests write `ModeObjectUse` directly; the real path is `UseGameObject` → `npc_interaction::process_game_object_uses` → `ModeObjectUse`, proven by the live run.
- Structures carry the game-object name of their kind, so automation can use `quest interact --npc "Storage Chest"` to use the nearest one.

## Sources

- [Survival bases contract](../../specs/survival-bases-client.md) and [Survival sailing contract](../../specs/survival-sailing-client.md).
- game-server `docs/specs/survival-mode.md` sections 12, 17, 19 and `docs/wiki/systems/survival-boats.md`.
- Retail Blizzard_HouseEditor (BasicDecorMode, StorageFrame), Blizzard_HousingControls and Blizzard_OverrideActionBar XML.
- Live proof: `data/diagnostics/survival-wp10-2026-11-15/` and `data/diagnostics/survival-boats-2026-11-18/live-5876/` (including pre/post stair traces and crop provenance).

## See also

- [[survival-hordes]]
- [[survival-environment]]
