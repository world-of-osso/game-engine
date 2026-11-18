# Survival traders, missions, bot survivors and vehicles on the client

A survivor (game-server `docs/specs/survival-mode.md` sections 15 "Survivors, traders and missions", 16 "Vehicles" and 19 "Interaction UI") talks to the traders and mission givers of the trader settlements, barters with no money, takes missions, recruits bot survivors to its base and rides a motorcycle or a horse. The server owns every NPC, stock, mission and vehicle (`survival_wp12_messages.rs`); the client shows them in the Retail frames that exist for the same jobs: the QuestFrame and GossipFrame greeting, MerchantFrame for stock, TradeFrame for both offers, the LootFrame for cargo, the objective tracker, the player cast bar and the OverrideActionBar. Standard characters and standard NPCs see no change.

## What it must do

Dialogs and missions
- [x] Right-clicking a survival NPC (`ModeNpc`, interact range as any NPC) opens the QuestFrame greeting from `SurvivalNpcDialog`: the NPC's text, its settlement trust as `Sentinel Hill: Neutral (0/100)` (`FACTION_STANDING_LABEL`), its options as gossip options and its missions as the giver's quest list (yellow `!` offered, grey `?` accepted, yellow `?` ready).
- [x] Clicking a mission asks for its page; `SurvivalMissionDetail` shows the QuestFrame detail (offer), progress or reward page, its story ending with the trust it earns, its required items as objectives and its reward items with no money. Accept, Continue and Complete send the mission request; Decline and Goodbye close the frame without a request.
- [x] Active missions (`SurvivalMissionLog`) are the quest log under a `Missions` header and are all tracked in the objective tracker with their objective counts; abandoning one from the log (`ABANDON_QUEST` popup) sends `SurvivalMissionAbandon`.
- [x] Mission events print Retail's lines: `Quest accepted: %s`, `%s completed.`, `%s (Complete)` in chat; refusals (`Your quest log is full.`, `You are already on that quest.`, `You don't have the required items with you.  Check storage.`) in the UIErrorsFrame. A turned-in mission closes its reward page.
- [x] Recruit, Give supplies, Collect and Dismiss print what happened (`Transient joins your base.`) or the refusal in the UIErrorsFrame. Recruitment retains the NPC's textured QuestFrame portrait when its world model is already cached.
- [x] NPC and rescue notifications require a real survivor name. Rescue alerts require a named location. Missing data is logged as an error and produces no substitute player-facing line.
- [x] A rescue alert names the bot and the place in the UIErrorsFrame info line and chat (`Transient is under attack near Goldshire!`); its end says whether the bot was rescued.

Barter
- [x] Choosing a trader's barter option closes the greeting and opens the Retail MerchantFrame with the backpack (`MerchantFrame.lua:145-173`). It uses `MerchantItemTemplate` (two columns of five, XML:3-83,127-185), the NPC's name and portrait, limited stock, native paging, and a barter value at the alternate cost anchor instead of money. Buyback, repair and sell-junk do not apply. Clicking a stock cell asks for one item, Shift-click for up to a stack (the WP12 barter rule).
- [x] The adjacent Retail TradeFrame shows the survivor's offer on the left and requested items on the right, with `Value: N` in the money insets and the trader's accept highlight while the offers balance (`TradeFrame.xml:288-470`; `TradeFrame.lua:206-224`). Clicking an asked-for item puts it back. Closing either frame closes both; a stock update is not a new service session.
- [x] Right-clicking or dropping a bag item offers it; clicking an offered item takes it back; Trade confirms (`SurvivalBarterAction::Confirm`); Cancel, the close button and Escape close the barter. `Trade complete.` follows a trade; a refusal (`That's not a fair trade.`, `That item is currently sold out.`) shows in the UIErrorsFrame.

Vehicles
- [x] An idle mounted rider keeps native Mount (AnimationData 91) at the mount model's MountMain point. Ground-foot correction must not straighten the rider's knees or move the rider's skeleton away from the saddle.
- [x] A repair or a taming runs on the player cast bar (`SurvivalVehicleProgress`) named `Repair Engine`, `Taming` with the `Trade_Engineering` or `Ability_Hunter_BeastTaming` icon.
- [x] While the survivor rides, the OverrideActionBar replaces the main action bar: the motorcycle's Mechanical and the horse's Natural `UnitVehicleSkin` (`Interface\PlayerActionBarAlt`), the vehicle's condition as the health bar and its fuel or stamina as the power bar with Retail's `%s/%s (%s%%)` tooltips (one decimal place for fuel, whole stamina), its actions on the buttons (motorcycle Refuel, Cargo; horse Feed, Water, Calm, Cargo), ACTIONBUTTON1-6 pressing them, and the Leave button dismounting. The needs HUD and the conditions row over it dock above the bar while it shows, 4 px over its art under the centre (Divider2's top, 112 px), as they dock above the action bars; a place saved in HUD Edit Mode keeps its place.
- [x] The cargo opens in the LootFrame with its load in the UIErrorsFrame info line (`Mechano-Hog cargo: 0.0/20 kg`) on opening and when the server reports a new cargo weight; fuel and stamina changes do not repeat that line. Clicking a row takes it back, including when the LootFrame is on top of a unit frame. A click on the uncovered unit frame still selects the unit. Right-clicking a bag item stores its stack; closing the frame closes the cargo.
- [x] Vehicle refusals show their text in the UIErrorsFrame (`Out of fuel.`, `Requires Mechanics 3`).
- [x] Parked vehicles replicate `SurvivalVehicleInfo`; the client's replica codec knows it, so connecting to a server with the WP12 protocol does not fail.

## How it works

- [Survival traders and missions](../wiki/systems/survival-npcs-client.md).
- [Mount pose and foot contact](../wiki/systems/mounts.md#foot-contact-on-a-seat).
- game-server `docs/specs/survival-mode.md` sections 15, 16; game-server `crates/server-survival/src/npcs/`, `vehicles/`.

## Implementation inventory

- `godot/ui-survival/src/npc_dialogs.rs` — dialogs and mission pages as QuestFrame pages and the quest log; QuestFrame requests routed back to survival requests (mission quest IDs from `MISSION_QUEST_BASE`, options from `OPTION_BASE`).
- `godot/ui-survival/src/npc_client.rs` — `SurvivalNpcClient`: open dialog, mission titles, barter, vehicle, cargo, the work's cast and every answer's line.
- `godot/ui-survival/src/barter.rs` — paged MerchantFrame stock and a TradeFrame quote from the same authoritative barter state; TradeFrame requests become barter actions.
- `godot/ui-survival/src/vehicle_bar_component.rs`, `vehicle_bar.rs` — the OverrideActionBar screen and its state from `SurvivalVehicleState`.
- `godot/ui-model/src/ui/screens/trade_frame_component.rs` — `TradeFrameState::barter`: values instead of money, asked-for slots that click.
- `godot/rust/src/survival_npcs.rs` — the host: events, routing, the vehicle bar canvas, the cargo window, ACTIONBUTTON keys while riding.
- `godot/rust/src/account_survival_npcs.rs` — message dispatch (`AccountEvent::SurvivalNpc`) and the survival requests.
- `godot/rust/src/quests.rs`, `trade.rs`, `loot.rs`, `bag_cursor.rs`, `spells/casting.rs`, `spells/action_bar.rs`, `spells.rs` — the routing hooks.
- `godot/rust/src/ui/survival_vehicle_bar.rs` — the vehicle bar canvas.
- `godot/rust/src/{world_mount,world,foot_ik}.rs` — the rider's seat, animation, and release of ground-foot correction.
- `godot/network/src/lib.rs`, `godot/network/src/replica/codec.rs` — bridge subscriptions and the `SurvivalVehicleInfo` codec.

## Tests asserting this spec

- `godot/ui-survival/src/npc_dialogs.rs` tests — greeting with trust and options, mission pages and request routing (standard quests untouched), the tracked mission log, event lines.
- `godot/ui-survival/src/npc_client.rs` tests — dialogs, pages, log, turned-in reward page closing, rescue lines, the work's cast bar and icon, the cargo window and its load line on open and after transfer.
- `godot/ui-survival/src/barter.rs` tests — the Trader's highlight and amounts in the quote; the second MerchantFrame page displays real stock and clicks request the correct item.
- `godot/ui-survival/src/vehicle_bar.rs` tests, `godot/ui-survival/tests/vehicle_bar.rs` — skins, bars, buttons and their requests; OverrideActionBar layout (`CalcSize` 930 with exit, buttons at BOTTOM -277,17, bars inside the end caps).
- `godot/tests/mounted_rider_probe.gd` — Brown Horse native pose check, run after the frame draws on the private Survival and Standard realms: animated knee angles, saddle height, and skeleton origin.
- `godot/ui-model/tests/trade_barter.rs` — a player trade keeps its money and inert partner slots; a barter shows values and clickable asked-for slots (Forever skin).
- `godot/rust/src/account_survival_npcs.rs` tests — survival messages become `AccountEvent::SurvivalNpc`.
- Live proof (UDP 5874, Forever skin): `data/diagnostics/survival-traders-missions-2026-11-18/live-7/` shows the stock, returned request, balanced trade and inventory change, mission log, named rescue alert, and active escort after the siege. The earlier UDP 5856 run is historical WP12 evidence.

## Known gaps (current cycle)

- [ ] The TradeFrame's two name texts are drawn under the Forever window chrome (also for player trades); the frame component predates this work.
- [ ] Claim-based recruitment is covered by the server library tests, not the UDP 5874 capture. Without a claim the server answers `Your group has no base.`.
- [ ] A named distress radio report is pending narrative review. The separate system alert already names the bot and place. The approved rescue objective text does not describe the escort step.

## Out of scope

- A world map pin for rescue events (the alert names the place).
- Horse pitch/aim (`HasPitch`): survival vehicles have none.
