# Survival farming and fishing (client)

A survivor's farm plots, field work and fishing show in the Retail frames: field work and the fishing wait run on the player cast bar as their Retail spells, farm plots carry their state in the object tooltip, the bobber takes the interact cursor, and a hooked fish shows Retail's `TugOfWar` UI widget while the survivor holds the reel. Rules and numbers: game-server `docs/specs/survival-mode.md` section 13 "Farming", section 14 "Fishing" and section 19 "Client presentation"; work package WP11 in game-server `docs/wiki/design/survival-architecture.md`. Implementation: [survival fields client](../wiki/systems/survival-fields.md). Protocol: shared-protocol `src/protocol/survival_wp11_messages.rs` (`SurvivalFarmPlot`, `SurvivalFieldWorkProgress`, `SurvivalFieldWorkFailed`, `SurvivalCancelFieldWork`, `SurvivalFishing`, `SurvivalReelTension`, `SurvivalReel`, `SurvivalStopFishing`) and `src/protocol/survival_world_fields_messages.rs` (`SurvivalWorldFieldPlot`).

## What it must do

### Farm plots
- [x] A plot is a game object (template `SURVIVAL_FARM_PLOT_ENTRY`, GOOBER): the soil (Sunsong Ranch `pa_farmsoil_untilled.m2` / `pa_farmsoil_tilled.m2`) and, from sprouting on, the crop standing on it (`v4w_farmcrops_*`). Both take the interact cursor; a right-click uses the plot, and the server does what it needs next (till, plant, pick pests, water, harvest, clear).
- [x] The object's name is the server's: "Untilled Soil", "Tilled Soil", then "<Planted|Sprouting|Growing|Ripe|Parched|Infested|Withered> <crop>". A changed name or soil model replicates while the survivor stands nearby.
- [x] The tooltip shows the name and, from the last `SurvivalFarmPlot` of the soil or its crop, lines under it (white, warnings in `RED_FONT_COLOR`): "Till the soil with a hoe." / "Ready to plant." / "Growth: N%", "Ripe in <time>" and "Watered today" or "Needs water" / "Ready to harvest.", "Withers in <time>" / "The crop has withered."; then "Nothing grows in winter.", "Out of season: not growing", "Infested: half the harvest" and "Covered against frost" as they apply. Times are game time as `SecondsToTime` spells it ("1 Day 4 Hr", "45 Min").
- [ ] A replicated soil or crop visual change blends without snapping, including first growth, ripening, withering, harvesting, and clearing. If the model has an authored M2 Spawn or Birth, play it on arrival. Otherwise, over 0.60 real seconds (chosen for Survival), different models crossfade and the new crop grows from 65% of its server scale; a scale change on the same model blends in place. A second change starts from the last shown opacity and scale. A growing-to-ripe update plays the authored Sunsong Ranch appearance kit once; an initial ripe snapshot does not play it. Both overlapping models contribute while they fade; a nearly invisible incoming model does not cut a hole in the outgoing model. The authoritative state and interaction do not wait for the visual blend.
- [ ] A `SurvivalWorldFieldPlot` ties the original ADT crop doodads to the normal plot object. Before harvest, the doodad is visible and pickable, with a server-provided title such as `Ripe Pumpkin` and the normal "Ready to harvest." tooltip; no duplicate crop model covers it. After harvest, the client hides those doodads and shows the normal tilled-soil model.

### Field work on the cast bar
- [x] `SurvivalFieldWorkProgress` `Started` shows the work on the player cast bar for its duration with the Retail spell the server names (`spell`): Till Soil 115344, the seed's plant spell and the crop's "Harvest <crop>" spell, Rusty Watering Can 111108, Vintage Bug Sprayer 115481, Tuskarr Fishing Net 188264. Work without a Retail spell shows its name ("Picking Pests", "Cutting Ice", ...) with its item's icon.
- [x] `Completed` finishes the bar; `Interrupted` and `SurvivalFieldWorkFailed` show the interrupted bar.
- [x] Escape (`ToggleGameMenu`'s `SpellStopCasting`) sends `SurvivalCancelFieldWork` while field work runs and `SurvivalStopFishing` while fishing, and opens nothing else.

### Fishing
- [x] A survivor's right-click on a fishing pole in its bags uses it (the cast) instead of equipping it: Retail poles are profession tools (Item.csv 12.1.5.70448: class 19 "Profession", subclass 9 "Fishing", InventoryType 29), older ones weapons of subclass 20; other players equip them as before.
- [x] `SurvivalFishing` `Cast` channels Retail Fishing (131476) on the cast bar for the bite wait; the bobber (template `SURVIVAL_FISHING_BOBBER_ENTRY`, FISHINGNODE, display 668) takes the interact cursor and plays its bite animation (153) when a fish bites. A right-click on it hooks the fish.
- [x] `Reeling` ends the channel and shows the tension bar; the reel is held while the right mouse button or the `INTERACTTARGET` key is down, and each change is sent once as `SurvivalReel`.
- [x] An end other than a catch, and a refused cast, show their text in the UIErrorsFrame: "Your fish got away!" (`ERR_FISH_ESCAPED`), "No fish are hooked.", "Your line broke!", "Your cast didn't land in fishable water" (`SPELL_FAILED_NOT_FISHABLE`), "Requires Fishing Line", ...; refused field work "Requires <item>" (`SPELL_FAILED_TOTEMS`) or the protocol's text ("It isn't ripe yet.", "Out of range", ...).

### Tension bar
- [x] Retail `TugOfWar` (`Blizzard_UIWidgetTemplateTugOfWar`) with texture kit `genericwidgetbar` (UiTextureAtlas 2566, `interface/widgets/genericwidgetbar.blp`, 5334713) and frame kit `plain`, in `UIWidgetPowerBarContainerFrame`: the 176-wide middle between its ends, the neutral zone (the tension window) tinted `DARKYELLOW_FONT_COLOR` with its glow while the marker is inside, the marker at the line's tension and an arrow for 1 s on the side it last moved.
- [x] The bar is a bottom managed frame: `BOTTOM_FRAME_CONTAINER_MARGIN` (15) above the shown bottom action bars, and stacked 15 above the survival needs HUD where that stands in its place.
- [x] The bar's state comes from `SurvivalReelTension` (10 Hz while reeling) and hides when the fish is landed, lost or the line breaks.

### Survival server-defined items
- [x] Items the survival mode has that Retail does not (game-server `crates/server-survival/data/defined_items.tsv`, IDs 9000001-9009999 above Retail's 287078) are in the client's Retail item catalog from `godot/ui-model/src/game/defined_items.tsv`, an identical copy: each is its template Retail item's entry with the table's name, class, quality, stack, sell price, icon and description, so bags, cast bars, recipes and tooltips name and draw it like a Retail item. A defined ID that is a Retail item, or a missing template, fails the catalog load.
- [x] Spinach Seeds 9000001 (`inv_farm_seedofharmony2` 656445), Spinach 9000002 (`inv_misc_plant_01` 237424, the Retail leafy-greens icon) and Spinach Soufflé 9000003 (`inv_cooking_90_phantasmalsoufflefries` 3671897, Retail's soufflé icon), requested 2026-11-15.
- [x] Harvesting a crop without a Retail harvest spell (spinach) shows "Harvest" with the crop's icon on the cast bar; planting it shows "Planting" with the seed's.

### Leaving
- [x] Leaving the world forgets the plots, the running work and the fishing state.
- [ ] Leaving the world also removes world-field pick areas and restores any suppressed ADT doodads before clearing their bindings.

## Live evidence

- `data/diagnostics/survival-wp11/` (private server UDP 5854, Farmer survivor Wpeleven, Forever skin, `GAME_SERVER_SURVIVAL_FARM_SPEED=120`): till, plant and water a Maclure Vineyards plot, its tooltip through the stages, the harvest cast bar and two Green Cabbage in the bags; at Crystal Lake the Fishing channel, the bite, the tension bar and a Raw Longjaw Mud Snapper landed (`shots-run3`). 3× crops: `/syncthing/AgentShared/2026-11-15/survival-wp11/`.

## How it works

- game-server `docs/specs/survival-mode.md` sections 13, 14, 19.
- [Survival fields client](../wiki/systems/survival-fields.md) — plot state, field doodad picking and visibility, and fishing UI.
- [Sunsong Ranch crop transitions](../wiki/investigations/sunsong-crop-transitions.md) — source rows, video evidence and what Survival adds.
- [Rebuild guard](../wiki/systems/rebuild-guard.md) — the tension bar rebuilds only when its state changes.

## Implementation inventory

- `godot/ui-model/src/survival_fields.rs` (+ `_tests.rs`) — plot, field work, fishing and reel state; cast bar IDs and item art; tooltip lines; refusal text.
- `godot/ui-model/src/ui/screens/fishing_tension_component.rs`, `godot/ui-model/tests/fishing_tension.rs` — the TugOfWar widget and its docking.
- `godot/ui-model/src/talking_head.rs` — `dock_above`, shared with the talking head.
- `godot/ui-model/src/game/bag_data.rs` — `survival_container_item_request`.
- `godot/ui-model/src/game/defined_items.rs`, `defined_items.tsv` (+ `_tests.rs`), `godot/ui-model/tests/item_catalog_pending.rs` — survival server-defined items in the item catalog.
- `godot/rust/src/survival_fishing.rs` — tension bar UI, reel input, UIErrorsFrame lines.
- `godot/rust/src/spells/casting.rs` — field work and fishing on the player cast bar, `stop_survival_action`.
- `godot/rust/src/tooltip_units.rs` — `farm_plot_lines`.
- `godot/rust/src/survival_world_fields.rs` — binds world-field doodads to plot picks, fades them on harvest and clears bindings on reset.
- `godot/rust/src/game_objects/farm_visuals.rs` — tracks active Survival farm blends and their old and new model opacity and scale.
- `godot/rust/src/game_objects.rs`, `godot/rust/src/meeting_stones.rs` — bobber cursor and use; no duplicate model for a ripe world-field anchor, tilled model after harvest.
- `godot/rust/src/bag_cursor.rs` — a survivor's bag use of a fishing pole.
- `godot/rust/src/account.rs`, `godot/network/src/lib.rs` — incoming plot updates and field messages, plus the existing fishing/cancel sends.
- Automation used by the live proof: `ui.mouseDown`/`ui.mouseUp` (`godot/network/src/ui/js_automation.rs`, `godot/rust/src/js_automation.rs`), `hover --gameobject` and `inventory use` (`godot/cli`, `godot/rust/src/ipc/dev.rs`, `godot/rust/src/ipc/items.rs`).

## Tests asserting this spec

- `godot/rust/src/account_game_modes_tests.rs::survival_farming_and_fishing_messages_reach_the_fields_state` — verifies world-field updates preserve the plot state and forward doodad visibility changes.
- `godot/rust/src/game_objects/farm_visuals.rs::tests` — start, midpoint and end of seedling → cabbage, same-model ripening, and interrupted wither → removal.
- `godot/tests/survival_farm_crossfade_pixels.gd` — both overlapping M2 models reach the framebuffer near the start and at the midpoint.
- Private live captures at Brackwell Pumpkin Patch and Maclure Vineyards — verify crop picking, harvest, doodad hiding and the tilled-soil model.
