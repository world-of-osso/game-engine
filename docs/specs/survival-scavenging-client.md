# Survival scavenging and crafting on the client

A survivor (game-server `docs/specs/survival-mode.md` sections 11 "Scavenging" and 18 "Crafting") searches containers, takes what they hold and crafts survival recipes. The server owns contents, timers and recipes (`survival_wp9_messages.rs`); the client shows them in the Retail frames that already exist: the player cast bar, the LootFrame and the ProfessionsFrame. Standard characters see no change.

## What it must do

- [ ] Authored containers retain their chest GameObject and right-click behavior. In Stormwind Countryside, the actual storage furniture in ADT and WMO scenery also takes the interact cursor and a right-click, or left-click with `Interact On Left Click` enabled. The same `UseGameObject` request uses the invisible survival proxy; the client does not draw another model. Empty furniture still accepts a search. Standard characters get no furniture interactions.
- [ ] A search or a craft runs on the player cast bar (`PlayerCastingBarFrame`): `SurvivalActionProgress::Started` starts a cast of its duration named `Searching...` (GlobalStrings `SEARCHING`) or the recipe's name, with the icon of Retail `Opening` (spell 3365, the chest-opening cast) for a search and the output item's icon for a craft; Forever draws its blue fill over the grey track as for any player cast; `Completed` finishes it (`UNIT_SPELLCAST_STOP`, the finish fade) and `Interrupted` interrupts it (`Interrupted`, the hold fade). A completed craft followed by the next craft of `Create All` finishes the first bar before the next starts.
- [ ] A completed search opens the container's contents in the Retail LootFrame (`SurvivalContainerContents`), anchored like corpse loot. Clicking a slot asks to take it (`SurvivalContainerTake`); closing the frame releases it (`SurvivalContainerRelease`). Auto loot (option, Shift toggle) takes every slot. A slot another survivor took disappears (`SurvivalContainerSlotRemoved`); only the survivor's own takes print `You receive loot:`. `SurvivalContainerClosed` closes the frame. A refusal shows its text in the UIErrorsFrame (`You are carrying too much.`, `It's empty.`, `You are too far away.`).
- [ ] The ProfessionsFrame opens on survival recipes with the Toggle Professions key (survivors have no profession book) and by right-clicking a survival crafting station: a workbench, campfire, forge, anvil, stove, tanning rack, loom, alchemy table or smokehouse (`SURVIVAL_WORKBENCH_ENTRY`, `SURVIVAL_CAMPFIRE_ENTRY`, `SURVIVAL_STATION_ENTRY`, interact cursor). Its title is `Survival Crafting` with the `INV_Misc_Wrench_01` portrait; only the Recipes tab shows (`ProfessionsFrameMixin:UpdateTabs` hides tabs a profession lacks) and the recipe list has no Recrafting entry. Recipes group by station (`By Hand`, then the protocol's `SurvivalCraftStation::STATIONS` order: `Campfire`, `Workbench`, `Forge`, `Anvil`, `Stove`, `Tanning Rack`, `Loom`, `Alchemy Table`, `Smokehouse`; WP16), known recipes as learned and the others in the unlearned groups. No favorites, cooldowns, quality slots or concentration.
- [ ] The schematic shows the selected recipe's requirements in `RequiredTools` (RecipeSchematicForm.xml:215, GameFontHighlightSmall2, 392x60 at OutputText BOTTOMLEFT y-3): `PROFESSIONS_REQUIRED_TOOLS` (`Requires:` in `NORMAL_FONT_COLOR`) and the station and tools joined by `, `, unmet ones in `RED_FONT_COLOR` (`StringUtil.JoinAlternatingConditionalColor`): `Requires: Forge` with Forge red until the server reports a forge the survivor may use within reach (`SurvivalStationsNearby`; a base's station serves only its claim's group and grants).
- [ ] Create and Create All send `SurvivalCraft` for the quantity or every craftable one; both are disabled while a requirement is unmet or an action runs. A refused craft shows Retail's text in the UIErrorsFrame: `Requires <station>` (`SPELL_FAILED_REQUIRES_SPELL_FOCUS`), `Requires <tool>` (`SPELL_FAILED_TOTEMS`), `Missing reagent: <item>` (`SPELL_FAILED_REAGENTS`), `Interrupted`, or the server's text.
- [ ] Escape stops a running search or craft (`SurvivalCancelAction`) before it closes windows, in the place of `SpellStopCasting` in Retail `ToggleGameMenu`; moving or being hit stops it on the server.
- [ ] Entering the world drops the previous character's recipes and stations; the entering survivor's list follows.
- [ ] When a survivor uses a recipe book successfully, the recipe moves from Unlearned to Learned as soon as the server's list changes. Casting still requires the ordinary station and reagents.
- [ ] A book or skill threshold teaches a new recipe through the shared [recipe learning feedback](professions-frame.md#data): a System chat line, Forever alert, and authored sounds. Starter and saved recipes do not announce on entry.
- [ ] The installed Repair Kit (217965) shows its approved Survival use in its bag tooltip. Using it sends ordinary bag item use; the server supplies the new durability values or refusal.

## How it works

- [Survival furniture interaction](../wiki/systems/survival-furniture-client.md) — placement keys, streaming and the shared click path.
- `game_engine_ui_model::survival_scavenging::SurvivalScavengingState` (`Account::survival_scavenging`) keeps the recipes, the stations in reach, the running action as a `CastState`, ended actions and refused crafts; it builds the ProfessionsFrame book (`ProfessionBook` with survival recipe IDs), the requirements and their text, craft requests and error lines.
- `GameClient::update_cast_bars` feeds the survival action to the player's `PlateCasts` bar when no replicated cast runs, and calls `spell_go`/`spell_failure` for ended actions first.
- `LootMessage::Container*` reach `GameClient::receive_loot_message`; `Loot::container` marks the open window as a container's so frame actions send survival takes and releases.
- `Professions::survival` switches the ProfessionsFrame to the survival book; `GameClient::survival_profession_view` sets title, portrait, Recipes-only tabs and `required_tools`.

## Implementation inventory

- `godot/ui-model/src/survival_scavenging.rs` — state, book, requirements, errors.
- `godot/ui-professions/src/professions_frame.rs`, `professions_frame_slots.rs` — `required_tools`, `recipes_only`, `RequiredTools` FontString.
- `godot/rust/src/account.rs` — `survival_scavenging`, message routing, `LootMessage::Container*`, survival take/release/cancel/craft sends.
- `godot/rust/src/loot.rs` — container windows in the LootFrame.
- `godot/ui-model/src/ui/screens/casting_bar_frame_component.rs` — Forever's player track is the holder's colour, so a cast after the idle bar keeps its fill on top.
- `godot/rust/src/spells/casting.rs` — the action on the player cast bar with its art (`survival_cast_art`); `stop_survival_action` for Escape (`godot/rust/src/lib.rs`).
- `godot/rust/src/professions.rs`, `professions_favorites.rs` — survival crafting in the ProfessionsFrame.
- `godot/rust/src/game_objects.rs`, `merchant.rs` — station cursor and use; pointer input and interact cursor for furniture.
- `godot/rust/src/survival_furniture.rs`, `terrain/objects.rs` — bind each replicated furniture target to its existing streamed ADT or WMO model, so the normal picker tests the visible triangles.
- `godot/network/src/lib.rs` — bridge subscriptions.

## Tests asserting this spec

- `godot/ui-model/src/survival_scavenging_tests.rs` — book by station with known recipes learned, craft requests, requirements and their coloured text, the action's cast and its end, Retail error lines; `Requires: Forge` red with only an anvil or workbench near and met with a forge, and the station groups' order (WP16).
- `godot/ui-professions/src/professions_mixed_tests.rs` `professions_recipes_only_book_has_one_tab_no_recrafting_row_and_its_required_tools` — Recipes tab only, no Recrafting row, the RequiredTools line.
- `godot/ui-model/tests/player_cast_spark.rs` `forever_player_cast_after_an_idle_bar_keeps_its_fill_on_top_of_the_track` — the live order: idle bar, then a player cast.
- `godot/rust/src/account_game_modes_tests.rs` `survival_scavenging_messages_reach_the_loot_window_cast_bar_and_crafting_state` — container messages travel as loot events, recipes, stations, progress and refusals reach the state.

## Known gaps (current cycle)

- [ ] Skill levels and learned recipe books come from the skills package (WP4); until it is merged the server reports only level-0 recipes as known and the frame shows no skill bar.
- [ ] Before the furniture protocol change lands, build against the matching isolated `shared-protocol` checkout via `SIBLING_SHARED_PROTOCOL`.

## Out of scope

- Building, base storage and the mobile base's workbench — WP10 ([survival bases](survival-bases-client.md)); base campfires, workbenches and the WP16 stations open crafting through the same station entries.
