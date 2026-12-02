# Survival health HUD

The survival health HUD shows a survivor's injuries, wound infection, illness and zombie infection as a row of Retail DebuffFrame buttons over the needs HUD, a Medic's triage as a chat line, and the corpse stashes of the survivor and its group on the minimap and world map with an offer to take one back. The server owns every value: game-server `docs/specs/survival-mode.md` section 7 "Injuries, illness and infection" is the design, section 19 places these outside the needs HUD ([survival needs HUD](survival-needs-hud.md)). The client turns `SurvivalHealth`, `SurvivalTriage` and `SurvivalCorpseStashes` (shared-protocol `survival_wp6_messages.rs`) into `SurvivalConditions` and `StashFlow` state (ui-model) and draws the row with the `game-engine-ui-survival` conditions frame.

## What it must do

- [x] `SurvivalHealth`, `SurvivalTriage` and `SurvivalCorpseStashes` reach the host as account events; the network bridge receives them.
- [x] Each condition is a button of Retail's `AuraButtonTemplate` (30×40, icon 30×30, `DebuffBorder` 40×40 from `uidebuffframes`, `Count` and `Duration` font strings; BuffFrame's own insides, `aura_button_contents`): the zombie infection ("Bitten" in stage 1, "Zombie Infection" later), the wound infection, each injury (bleeding, dirty dressing, sprain, fracture, deep wound, burn; "Splinted"/"Salved" once treated) and an illness, most urgent first, at most nine.
- [x] The count shows the bleeding stacks and the infection stages (hidden at 1, as Retail hides a count of 1); the duration shows the real time to the next stage, to healing or to recovery (`SecondsToTimeAbbrev`, the server's game minutes × its real seconds per game minute), white under 90 s.
- [x] Infections and the illness have the Disease border, injuries the untyped one. DebuffFrame shows dispel types by default (`ShowDispelType` 1, Mainline/EditModePresetLayouts.lua:441; BuffFrame.lua:1075), so the Disease border is `ui-debuff-border-disease-icon` (AuraUtil.lua:7, 20-23) with Retail's orange skull badge at its top right. Icons are those of Retail spells with the same meaning: Rend, Sprained Ankle, Broken Bone, Deep Wounds, Burn, Infected Wound, Food Poisoning, Bitten, You're a Zombie!.
- [x] Each button's tooltip gives the effect, the cure and the times; the zombie infection's gives its stage, the antidote bed rest left, the time to the next stage and the time to death.
- [x] The row is 310×40 (nine 30 px cells 5 px apart, `IconPadding` 5), its buttons centred, 6 px over the needs HUD at its HUD preset place (`HudLayout::survival_needs`, bottom-centred above the action bars); it is a HUD Edit Mode element ("Survival Conditions") saved relative to the bottom centre. It resyncs only when what it shows changes. Its tooltips open upward and its canvas sits under the needs HUD's, so neither covers the other's tooltips.
- [x] A dead survivor's Retail DEATH dialog names where releasing takes it: the server's `SurvivalHealth.release_to` swaps the text as Retail's dialog does in `OnShow` (Mainline/GameDialogDefs.lua:195-199), on Retail `DEATH_RELEASE_NOTIMER` (GlobalStrings 16261, "You have died. Release to the nearest graveyard?"): "You have died. Release to your bed?" or "You have died. Release to Goldshire?" (the nearest start point). A dialog already open takes the text when it arrives.
- [x] A treatment in progress (`SurvivalHealth.treating`) runs on the Retail `PlayerCastingBarFrame` (the replicated-cast bar path, `PlateCasts`): the treatment item's name and icon, the server's total and remaining time; it finishes when the treatment ends on time and shows Interrupted when the server stops it earlier. Retail names a bandage's bar after its use spell ("First Aid"); the client has no item-to-spell table, so it shows the item's name.
- [x] A Medic's triage is one system chat line: the target and each condition with its count and time.
- [x] Each corpse stash of the survivor and its group gets the same [corpse marker](minimap.md#map) as an owner's released corpse: gravestone in range, directional arrow at the rim, and a world map pin labelled "<owner>'s belongings".
- [x] A living survivor within the server's reach of a stash is asked with a StaticPopup ("Take back your belongings?", or "Take <owner>'s belongings?" for a group-mate's) and Accept sends `RecoverCorpseStash` once; a declined offer comes back only after leaving reach.
- [x] Live proof: the row, three tooltips, death, release, the stash arrow and pin, the offer and the recovered bags in Stormwind Countryside on a private server, Forever skin, with 3× crops; the survival DEATH dialog ("You have died. Release to Goldshire?"), the conditions row again and the Linen Bandage and Full Moonshine cast bars in run 7 (`shots/`, `crops/`; run 5 in `shots-run5/`, `crops-run5/`).

## How it works

- game-server `docs/wiki/design/survival-architecture.md` — WP6 and the client split.
- [Survival needs HUD](survival-needs-hud.md) — the HUD this row sits over.
- [Buff frame](buff-frame.md) — the Retail aura button template the row reuses.

## Implementation inventory

- `godot/ui-model/src/survival_conditions.rs` — `SurvivalConditions` (icons, counts, durations, tooltips), `triage_line`.
- `godot/ui-model/src/survival_stashes.rs` — `StashFlow` (stash offer popup); `corpse_markers.rs` — the common corpse/stash pin source.
- `godot/ui-model/src/ui/screens/buff_frame_component.rs` — `aura_button_contents`, shared with BuffFrame.
- `godot/ui-model/src/game/aura_display_data.rs` — `seconds_to_time_abbrev`.
- `godot/ui-model/src/death_flow.rs` — `corpse_blip`, shared with the own corpse; `set_release_text`, `survival_release_text`.
- `godot/ui-model/src/survival_treatment.rs` — `TreatmentCast`, the treatment as a cast.
- `godot/rust/src/spells/casting.rs` — the treatment on the player cast bar, its item icon.
- `godot/ui-model/src/hud_edit_elements.rs` — "Survival Conditions" Edit Mode element.
- `godot/ui-survival/src/conditions_component.rs` — the rsx! row.
- `godot/rust/src/survival_health_hud.rs` — host: health, triage and stash events, the row's canvas, the stash popup.
- `godot/rust/src/ui/survival_conditions.rs` — RegistryUi entry points.
- `godot/rust/src/{minimap,world_map,party_frames,death_flow,chat}.rs` — stash arrows, pins, popup dispatch, triage line.
- `godot/rust/src/account.rs`, `godot/network/src/lib.rs` — message routing, `send_recover_corpse_stash`.

## Tests asserting this spec

- `godot/ui-model/src/survival_conditions_tests.rs` — Bitten with times, later stages and the antidote course, injuries (stacks, healing, risk), urgency order and textures, triage line.
- `godot/ui-model/src/survival_stashes_tests.rs` — offer and accept, decline until leaving reach, minimap positions; `ui_map_data_tests.rs` — released stash position and label on both maps.
- `godot/ui-model/src/survival_treatment_tests.rs` — the treatment cast, its clock, finish and interruption.
- `godot/ui-model/src/death_flow.rs` `deathstate_survivor_release_names_its_place_both_skins` — the start point and bed texts, also for an open dialog.
- `godot/ui-survival/tests/conditions.rs` — row geometry and centring, button insides and tooltip, empty row.
- `godot/rust/src/account_survival_health_tests.rs` — the three messages reach the host.
- `godot/ui-model/src/death_flow.rs` tests, `godot/ui-model/tests/buff*.rs` — the shared corpse arrow and aura button stay unchanged.
- Live: `data/diagnostics/survival-wp6-2026-11-15/` (run 5 `drive-run5.sh`, `health-run5.js`, `shots-run5/`, `crops-run5/`; run 7 `drive-run7.sh`, `health-run7.js`, `shots/`, `crops/`).

## Known gaps (current cycle)

- [ ] The protocol revision is shared-protocol `survival/wp6`; building needs `SIBLING_SHARED_PROTOCOL` pointing at it until it lands.

## Out of scope

- Other survivors' conditions on party frames — the design shows them only through a Medic's Triage.
