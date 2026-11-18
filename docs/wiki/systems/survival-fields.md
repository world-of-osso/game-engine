# Survival farming and fishing (client)

How the client shows a survivor's farm plots, field work and fishing (spec: [survival farming and fishing](../../specs/survival-fields-client.md); rules: game-server `docs/specs/survival-mode.md` 13, 14).

## State

`game_engine_ui_model::survival_fields::SurvivalFieldsState` (on `Account::survival_fields`) holds what the server sent: the last `SurvivalFarmPlot` per soil object (and crop object → soil), the running field work or fishing channel as a `CastState`, the fishing phase and bobber, the last `SurvivalReelTension`, and refusals waiting for the UIErrorsFrame. It is plain data; the GDExtension reads it each frame:

- `spells/casting.rs` feeds `cast()` to the player cast bar beside spell casts and survival searches/crafts. The bar's spell is the Retail spell the server names in `SurvivalFieldWorkProgress::spell` (its name and icon from the spell catalog); work without one gets a cast ID above every Retail spell (`0x5357_0000 + kind`) and its item's icon (`cast_item`). `stop_survival_action` sends the cancel or stop message on Escape.
- `survival_fishing.rs` builds the tension bar `RegistryUi` on the first hooked fish (art `FISHING_TENSION_ART_FDIDS` extracted first), then only `set_state`s it, which rebuilds when the `FishingTensionState` changes. While reeling it samples the right mouse button and `INTERACTTARGET` and sends `SurvivalReel` when the held state changes (`SurvivalFieldsState::reel`).
- `tooltip_units.rs` adds `plot_tooltip_lines` under a plot object's name.

## Objects

Plots, crops, bobbers, nets, ice holes and racks are server mode objects with ordinary `GameObjectInfo`; `game_objects.rs` renders them by display ID. GOOBER and FISHINGNODE objects take the interact cursor and a right-click sends `UseGameObject` (`meeting_stones.rs` for the bobber). A plot's name reaches the replica (and the tooltip) at once. The stable GameObject root keeps the old stage visual until the new one has loaded; the blend takes 0.60 s. A display change leaves the outgoing mesh to fade after its pick shape is removed, and a scale-only change uses the same mesh. A despawned crop fades away while the server resets the soil. The [Ranch evidence](../investigations/sunsong-crop-transitions.md) covers the authored M2 search, the ripening dust cue and the chosen Survival timing. Farm crossfades tick instance transparency and transform on the existing materials. Forward+ puts the fading opaque batches in the transparent pass. The scenery-distance fade shader retains depth writes even there: it cannot be used for overlapping crop layers because a nearly transparent layer can hide the other one. The normal distance-fade path is unchanged.

## Existing world crops

The server's `SurvivalWorldFieldPlot` carries the normal plot state, each covered ADT MDDF unique ID and a hide flag. `account.rs` stores the nested plot in `SurvivalFieldsState` and forwards the message to `SurvivalWorldFields`. Before the first harvest, the client attaches a pick area from each crop doodad to the farm-anchor server ID; the anchor's `GameObjectInfo` has display ID 0, so it does not load a second crop model. After harvest, the client removes those pick areas and fades the original MDDF crop out when the tilled-soil model is ready. It applies the fade on top of scenery distance opacity, then suppresses the doodad. World reset removes the old bindings and restores suppressed doodads. The server names the anchor `Ripe <crop>`, and the existing plot tooltip adds “Ready to harvest.”

## Tension bar

Retail `TugOfWar` laid out as `UIWidgetTemplateTugOfWarMixin:Setup` with the `genericwidgetbar`/`plain` kits (`fishing_tension_component.rs`). It docks like the talking head: `dock_above(bars_top + BOTTOM_FRAME_CONTAINER_MARGIN, size, survival_needs_dock())`, so it sits over the survival needs HUD rather than on the second action bar row.

## Live proof harness

`/home/osso/.worktrees/logs/survival-wp11/live/` (`stage-server.sh`, `start-server.sh`, `drive-final.sh`, `wpeleven.js`): a private server on UDP 5854 with `GAME_SERVER_SURVIVAL_FARM_SPEED=120`, a Farmer survivor created by the JS script, tackle granted at character select, the plot worked through `quest interact --gameobject`, hovered with `hover --gameobject`, the rod used with `inventory use`, the bite read from `dump-scene` (bobber `animation=Some(153)`), and the reel held by the script's `ui.mouseDown("right")` rhythm (held 0.36 s of every 0.6 s, open loop: it lands some fish and loses others).

## Sources

- [client farming spec](../../specs/survival-fields-client.md) — visible farming and fishing behavior.
- [world-field message routing](../../../godot/rust/src/account.rs) — state update and host event.
- [world-field doodad binding](../../../godot/rust/src/survival_world_fields.rs) — pick areas, suppression and reset.
- [game-object rendering](../../../godot/rust/src/game_objects.rs) — the invisible ripe anchor and normal post-harvest model.
- [terrain doodad suppression](../../../godot/rust/src/terrain/objects.rs) — visibility and collision state.
- [network receive configuration](../../../godot/network/src/lib.rs) — registered client message.

## See Also

- [[sunsong-crop-transitions]] — Retail spawn, display and spell kit evidence.
- [[terrain]] — streamed ADT doodads and their scene lifecycle.
