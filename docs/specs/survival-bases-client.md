# Survival bases on the client

A survivor (game-server `docs/specs/survival-mode.md` sections 12 "Bases", 17 "Mobile base" and 19 "Interaction UI") claims a base, builds structures in the world, stores items in chests and grants other survivors access. The server owns claims, structures, builds, storage and access (`survival_wp10_messages.rs`); the client shows them in a build mode modelled on Retail's House Editor Basic Decor mode, a base panel and the player cast bar. Standard characters see no change.

## What it must do

- [x] A survivor that received `SurvivalBuildList` sees the owner bar of Retail `HousingControlsFrame` at the top centre (`controls-frame` behind the 68×68 `decor-controls-decoratemode-*` button, Blizzard_HousingControls.xml); clicking it enters and leaves build mode. Others see nothing.
- [x] Build mode opens the build drawer: the `HouseEditorStorageFrame` chest art with one `HousingCatalogEntry`-style tile per structure (`house-chest-list-item-default`, active while placed), the structure's icon and name, and a status line naming the survivor's base or asking for a Claim Stake. A tile whose skills are missing is disabled; one whose materials or tools are not in the bags is dimmed. The drawer tile (including a disabled tile) and the model being placed use the same GameTooltip content: material lines show bag `have/need`, and tool and skill lines read `Requires …`. Met requirements are white and unmet requirements are red. The tooltip also shows build time and health.
- [x] Picking a tile places that structure: its model (the build list's `GameObjectDisplayInfo` ID, loaded like a placed game object) follows the visible ground under the pointer, turned by the mouse wheel or the housing Rotate Left/Right bindings in 15° steps (one step per wheel turn; it keeps its facing while neither moves), tinted green where it may stand and red where it may not. Only the server verdict determines the tint and refusal text. The same checks govern starting the build: materials and tools in bags, skill, survivor state, claims, terrain and collision. An unchecked pose has no tint and cannot be placed.
- [x] Straight and right-angle Folk kit previews use the server’s 11 yd room grid, so the rendered doorway posts meet the adjacent walls and flat ceiling tiles share an edge.
- [x] The client requests a server placement check when the preview pose, builder position, bags, build list, claims, structures or shapes change. It also refreshes a held pose for changes it cannot see. A response for an old check does not change the preview. The server checks the final placement request again.
- [x] The instructions follow `HouseEditorBasicDecorModeTemplate.Instructions` (45-unit rows, RIGHT -30). Keycaps have fixed corners and room for the complete single-line binding name: `Select Structure` while nothing is placed; `Place Structure` (left click), `Rotate Left`, `Rotate Right` (bound keys, else `Mouse Wheel Up/Down`) and `Cancel` (`Escape`) while placing, and the red reason under them while the preview is invalid.
- [x] A left click on the world places a valid preview (`SurvivalPlaceStructure`) and ends placing; an invalid one stays and shows its reason in the UIErrorsFrame. A right click or Escape drops the placement; Escape then closes the base panel, then leaves build mode, before it stops a running action or closes windows. A left click on a structure in build mode while nothing is placed opens its panel.
- [x] A build or repair runs on the player cast bar (`SurvivalBuildProgress`): `Building <structure>` / `Repairing <structure>` with the structure's drawer icon; completed finishes the bar, interrupted interrupts it. Escape stops it (`SurvivalCancelBuild`).
- [x] Refusals (`SurvivalBuildResult` errors other than `Interrupted`, `SurvivalStructureRefused`) show their text in the UIErrorsFrame.
- [x] Using a structure the server opens (`SurvivalStructureOpened`, `SurvivalStorageContents`) shows the base panel: a `ButtonFrameTemplate` window with the structure's icon as portrait, its health (with Quick Brace's share), owner, lock state, collected rain, whether the survivor respawns there and, for a Claim Stake, the claim radius, decay and granted survivors. Repair is enabled while damaged and usable, Take Down for the structure's or claim's owner, Lock/Unlock for the owner of a door, chest or wagon. The owner of a Claim Stake or wagon types a name and grants access, and removes a granted survivor. A survivor who knows Barricade sees it on a door it may use that no barricade boards yet; one who knows Quick Brace sees it on any structure it may use but debris. Both send `SurvivalAbility` with the structure's object as the target: Retail targets only units (the client's targeting filters picks to units), so the panel is where a structure becomes an ability's target.
- [x] An open storage shows its slots as item buttons (`UI-Backpack-EmptySlot` when empty) with the stored weight and capacity; clicking a stack takes it (`SurvivalStorageWithdraw`), right-clicking a bag item stores it (`SurvivalStorageDeposit`). Closing the panel closes the storage (`SurvivalStorageClosed`); the server closing it closes the panel.
- [x] Entering the world drops the previous character's bases state. A new connection receives the build list, shapes, claims and existing structures again, without needing a skill, position or settlement change.

### Roofs and heights (game-server spec 12 "Roofs and heights", WP10b)

- [x] The build list comes with `SurvivalStructureShapes`; the drawer offers the Plank Roof, Canvas Roof, Watchtower and Lean-to like every structure. A roof's preview snaps onto the top of the base's wall nearest the pointer (within the shapes' snap reach), on the pointer's side and turned as the wall, at the roof's game-object scale; it runs `survival_roof_placement`, the server's own snap, so the request carries exactly the pose the server accepts. Away from every wall top it is red with `A roof must rest on top of a wall.`
- [x] Outdoor perimeter placement previews the same two-end fit as the server when both neighbours are within snap reach. The preview and the placed model close at both joins and show the same size and facing.
- [x] A roof snaps its authored beam/eave support point to the wall top, not its model's lowest point: post feet must not lift the whole canopy above the survivor. The shelter rectangle must lie inside the visible canopy; a survivor counted as sheltered must have visible roof triangles above its head.
- [x] Roofs and the lean-to take no ground in the placement check: structures go up under them.
- [x] With 24 buildable structures, including the crafting stations, the drawer shows three tile rows (its WP10 height, clear of the chat frame at the bottom left) and scrolls the rest beside a `MinimalScrollBar`, one row per wheel step, as Retail's `HouseEditorStorageFrame` scrolls its catalog grid in a fixed frame. While placing, the wheel over the drawer scrolls it instead of turning the preview.
- [x] Climbing a watchtower's ladder runs on the player cast bar as field work (`Climb Up` 74922, `Climb Down` 74974). On the deck (`SurvivalLookout`) the fog draws back by the lookout's sight factor (lighting relit once on the change).
- [x] The camera: the survivor's own base's roofs, lean-tos and watchtowers fade (mesh transparency 0.7) while one of their roofs over the survivor's head (from its underside to the structure's top, in the shapes the server sent) stands between the camera and that head, and the camera's collision passes through them, so they never zoom it in. Other bases' roofs, other structures and the world collide as before; nothing else about the camera changes. Fades are written only when a roof starts or stops hiding the survivor or its model is rebuilt (`rebuild_guard` MaterialRebind).
- [x] No rain or snow falls and no snow lies on the ground, grass or models under a roof: a height map of the roofs' undersides (`survival_snow_roofs`, `survival_snow_roof_area`) masks the snow and precipitation shaders below them, redrawn only when the covers change or the survivor walks 32 yd off its middle (`rebuild_guard` ShaderBroadcast). Standard play never writes it; its area's side 0 skips it.

- [ ] User decision 2026-11-17: closed Folk kit cells with a ceiling light their inward wall faces, floor top and ceiling underside through the [WMO interior ambient path](../wiki/investigations/wmo-retail-lighting.md). Removing a wall or ceiling restores outdoor lighting. The outside surfaces, including an uncapped ceiling's walkable top, remain outdoor-lit.
- [ ] Roof options for the 11 yd cell: the Folk ceiling (`6426444`) alone is walkable. The Human Simple gable (`7420602`) rests on that ceiling and is not walkable. In preview and after placement, the same INFERRED fit centres its ridge, brings both gable faces to the walls and seats the eaves over the wall tops.
- [ ] The Roof Ladder preview snaps to an exterior wall of a closed kit cell with an uncapped ceiling. The existing cast bar shows Climb Up and Climb Down from the server. Capping a cell disables its climb route. No Lookout applies on the flat roof.

## How it works

- `game_engine_ui_model::survival_bases::SurvivalBasesState` (`Account::survival_bases`) keeps the build list, claims, structures, build mode, the running build as a `CastState`, refusals, the open panel and storage; it runs the placement check, builds the drawer and panel views and the requests.
- `GameClient::update_survival_bases` (`rust/src/survival_bases.rs`) syncs the build canvas and the panel canvas when their views change, moves the preview node (`GameObjects::preview_visual`) and re-tints it only when its validity changes, and dispatches frame actions. `update_survival_build_input` runs before the camera so the wheel turns the preview instead of zooming.
- World clicks reach `survival_build_pointer` in `unhandled_input` after ground spells; Escape reaches `cancel_survival_build` after ground targeting.
- Both canvases are laid out in UIParent units (`UiParent::for_viewport`); the panel registers the portrait `metal_frame` style like the quest windows (`show_quest_window`).
- The drawer stands 150 UIParent units from the top, below the damage and threat meters (chosen: Retail hides the HUD in the house editor, survival build mode keeps it); the base panel stands at the left like other UIPanel windows.

## Implementation inventory

- `godot/ui-model/src/survival_bases.rs` — state, placement, views, requests, tooltip and panel lines.
- `godot/ui-survival/src/bases_component.rs` — build controls, drawer, instructions and base panel screens.
- `godot/rust/src/survival_bases.rs` — host: canvases, preview, input, actions, deposits.
- `godot/rust/src/ui/survival_bases.rs` — `RegistryUi::show_survival_build`, `show_survival_base_panel`.
- `godot/rust/src/game_objects.rs` — `preview_visual`: a display's model without collision, pick area or emitters.
- `godot/rust/src/account.rs` — `survival_bases`, message routing, `send_survival_base`.
- `godot/rust/src/spells/casting.rs` — builds on the player cast bar and Escape's stop.
- `godot/rust/src/bags.rs` — right-click deposits; `godot/rust/src/input.rs` `take_scroll`.
- `godot/network/src/lib.rs` — bridge subscriptions, including server placement-check results.
- shared-protocol `src/protocol/survival_placement_collision_messages.rs` — preview check request and authoritative result.
- WP10b: `godot/rust/src/survival_roofs.rs` (own-roof fade and camera pass-through), `godot/rust/src/survival_environment/roof_snow.rs` (roof snow map), `godot/rust/src/camera.rs` `sync(.., passes)`, `godot/ui-model/src/survival_bases.rs` `hides_survivor`, `godot/rust/src/game_objects.rs` (`model_instance`, `set_transparency`, `collision_rid`), `godot/shaders/survival_snow.gdshaderinc` `survival_snow_open`, `godot/core/src/survival_sky.rs` `sight`, `godot/ui-model/src/survival_fields.rs` climb texts.

## Tests asserting this spec

- `godot/ui-model/src/survival_bases_tests.rs` — build list, claims and structures following the server; placement against the shared check (claim, exclusion, reach, water, slope, overlap); authoritative preview results, stale-response rejection, picking, rotating, placing and cancelling; selecting in build mode; builds and repairs on the cast bar and the refusals; storage take, deposit and both closes; tooltips, panel lines, drawer and panel views with what each survivor may do.
- `godot/ui-survival/tests/bases.rs` — build controls, drawer tiles, instructions while placing and the invalid reason; the base panel's lines, actions, grants and storage in both skins.
- `godot/rust/src/account_game_modes_tests.rs` `survival_bases_messages_reach_the_bases_state` — every bases message reaches the state.
- WP10b: `ui-survival/tests/bases.rs` `a_full_drawer_shows_three_rows_and_scrolls_to_the_rest`; `survival_bases_tests.rs` `a_roof_preview_snaps_onto_the_base_walls_top_as_the_server_does`, `roofs_cover_the_ground_take_none_and_are_the_bases_own_to_fade`, `a_roof_hides_the_survivor_only_while_it_is_over_the_head_and_crosses_the_sight_line`, `a_segment_crosses_a_box_only_through_it`, `an_idle_wheel_leaves_the_preview_facing_as_it_was`; `rust/src/survival_roofs.rs` tests (fades written only on change); `rust/src/survival_environment/roof_snow.rs` tests (undersides per texel, redraw only on change); `core/tests/survival_sky.rs` `a_lookout_sees_half_again_as_far_through_the_fog`; `snow_cover.rs` `standard_play_skips_the_snow_in_every_covered_shader`.
- WP10b model evidence: `game_objects.rs` `wooden_awning_canopy_stays_horizontal_over_the_sheltered_survivor` loads display 90529's real M2/SKIN, checks the beam vertex on the wall, horizontal triangles and cover samples against the rendered model transform.
- Live proof: `data/diagnostics/survival-wp10-2026-11-15/` (shots and 3× crops) — Builder survivor claims a base, places a chest over the stake (refused, red), a chest and a campfire (green), builds on the cast bar, stores items and opens the Claim Stake panel.

## Known gaps (current cycle)

- [ ] The protocol revision is shared-protocol `survival/wp10b`; building needs `SIBLING_SHARED_PROTOCOL` pointing at it until it lands.
- [ ] Moving the wagon follows the vehicles package (WP12); the client has no wagon driving yet.

## Out of scope

- Farm plot actions (tilling, planting, watering) — WP11 field work.
