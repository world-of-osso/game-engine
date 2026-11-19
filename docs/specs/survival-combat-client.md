# Survival combat on the client

A survivor (game-server `docs/specs/survival-mode.md` section 8 "Combat, ammunition and noise" and the abilities of section 4) fights with its weapon and its survival abilities instead of class spells. The server owns the bar, ammunition, noise and refusals (`survival_wp5_messages.rs`) and the ability outcomes (`survival_wp4_messages.rs`); the client shows them in the Retail frames that already exist: the main action bar, the player cast bar and the UIErrorsFrame. Standard characters see no change.

## What it must do

- [x] Right-clicking an attackable zombie while alive starts auto-attack; a survivor with no weapon swings with the native AttackUnarmed clip (16). Death discards the local auto-attack victim and does not queue new attacks, so a fresh click on the same zombie after release can attack again.
- [x] In Forever only, a survivor's Character frame has a Ranged item button to the right of Off Hand, with the same tooltip, item cursor and inventory operations as Main Hand. The Standard Character frame has no Ranged button. The Classic reference is [Gethe's Vanilla PaperDollFrame `CharacterRangedSlot`](https://github.com/Gethe/wow-ui-source/blob/classic_era/Interface/AddOns/Blizzard_CharacterFrame/Vanilla/PaperDollFrame.xml#L621-L634).
- [ ] A survivor draws the server-selected weapon and stows the other with no manual action. In the world, the ranged grip, Ready pose and attack clip match the weapon (bow or rifle grip), and its release plays the matching bow, gun or crossbow sound, even on a miss. A melee attack uses its melee clip and melee sounds. The M2 action blends into and out of the current pose and keeps the right item in hand until the clip ends.
- [x] The account connection subscribes to `SurvivalActionBar`, `SurvivalAmmo`, `SurvivalNoise` and `SurvivalCombatError`; without the subscription the bridge drops them before dispatch.
- [x] The main action bar shows the survivor's abilities from `SurvivalActionBar` (a new survivor's known abilities in order, saved by the server) with their action bar icons; pressing a slot's key or clicking it sends `SurvivalAbility` with the selected target. A survival slot and a standard action never share a slot: placing one clears the other.
- [x] Dragging an ability row from the Skills tab onto an action button places it there (`SetSurvivalAction`) and shows it at once; the server answers a refused placement with the unchanged bar.
- [x] Abilities that fire the ranged weapon (Aimed Shot, Steady Aim) show its ammunition in the button's `Count` (Retail `ActionButtonTemplate` `$parentCount`, `NumberFontNormal`, right-justified, `BOTTOMRIGHT -5,5`; Blizzard_ActionBar/Mainline/ActionButtonTemplate.xml:92-95; Forever re-skins it with its number font and shadow), `0` and the unusable tint without ammunition; a count above 9999 shows `*` (`ActionButton_UpdateCount`).
- [x] Buttons tint by usability like Retail `ActionButton_UpdateUsable`: not enough stamina, locked stamina or a load that forbids the ability grey the icon; a toggle that is on (Sprint) shows the `CheckedTexture` (ActionButtonTemplate.xml:164). Cooldowns from the `SurvivalSkills` snapshot sweep the button.
- [x] An aimed or channelled ability runs on the player cast bar (`PlayerCastingBarFrame`): `SurvivalAbilityResult::Started` starts a cast of its `cast_ms` named for the ability with its action bar icon; `Done` finishes it, `Cancelled` and a refusal at its end interrupt it; a refusal of another press during the cast (`Busy`) and instant abilities leave it running.
- [x] A held attack (`SurvivalCombatError`) shows its text in the UIErrorsFrame: `Out of ammo` (`SPELL_FAILED_NO_AMMO`), `Not enough stamina`, `Your weapon is broken`, `You cannot wield a two-handed weapon with a fracture` and `You cannot attack that target.`. A refused ability shows its own text.
- [x] Ability tooltips name the ability, its stamina cost, cast time, cooldown, effect and the ammunition it fires with its count.
- [x] Entering the world drops the previous character's bar, ammunition, noise and running cast; the entering survivor's follow.

## How it works

- [Dual-weapon presentation](../wiki/systems/survival-dual-weapon-client.md) — ranged paper doll, authoritative sheath and shot outcomes, and native release cues.

- `game_engine_ui_model::survival_combat::SurvivalCombatState` (`Account::survival_combat`) keeps the bar, ammunition, last noise, cooldowns and the running ability cast (`survival_ability_cast::AbilityCast`, cast IDs from `0x5341_0000`); it builds each slot's `SurvivalButton` (icon, count, usability, checked, cooldown) and its tooltip.
- `Account::dispatch_survival_combat_message` routes the WP5 messages; `dispatch_survival_skill_message` feeds ability results to the cast state before the host shows refusals.
- `GameClient::survival_slot`/`use_survival_slot` (`spells/survival_bar.rs`) put survival buttons on the main bar and send `SurvivalAbility`; `assignment.rs` keeps survival and standard slots exclusive; `bag_cursor::DragAction::Survival` carries a dragged ability.
- `GameClient::update_cast_bars` feeds the ability cast to the player's `PlateCasts` bar and calls `spell_go`/`spell_failure` for ended casts; `survival_cast_art` gives it the ability's icon.

## Implementation inventory

- `godot/network/src/lib.rs` — `NetworkBridge::account_config` subscriptions; `BridgeConfig::receives`.
- `godot/ui-model/src/survival_combat.rs` — bar, ammunition, cooldowns, buttons, tooltips, error texts.
- `godot/ui-model/src/survival_ability_cast.rs` — ability casts for the player cast bar.
- `godot/ui-model/src/ui/screens/main_action_bar_component.rs` — `Count`, `CheckedTexture` and `Usability` on action buttons in both skins.
- `godot/rust/src/account_survival_combat.rs`, `account_survival_skills.rs`, `account.rs` — message routing, `send_survival_action`.
- `godot/rust/src/spells/survival_bar.rs`, `spells/action_bar.rs`, `spells/assignment.rs`, `bag_cursor.rs`, `character_frame/survival_skills.rs` — bar use, placement and drag.
- `godot/rust/src/spells/casting.rs` — the ability on the player cast bar with its art.

## Tests asserting this spec

- `godot/ui-model/tests/forever_character_frame.rs::survival_ranged_slot_is_a_forever_only_equipment_button` — mode/skin gate, exact sibling placement, icon and item cursor route.
- `godot/rust/src/world_models.rs::survival_weapon_visual_swaps_the_gun_and_club_without_reequipping` and `animation/action_tests.rs::survival_shooting_clips_report_one_ranged_release` — real item placements and M2 firing events.

- `godot/ui-model/src/survival_combat_tests.rs` — `the_bar_holds_the_servers_slots_and_local_changes`, `shots_show_the_ammunition_count_and_grey_out_without_it`, `stamina_load_and_toggles_set_the_buttons_state`, `cooldowns_run_from_the_snapshot`, `ability_tooltips_name_cost_cooldown_effect_and_ammunition`, `refusals_read_as_the_ui_errors`.
- `godot/ui-model/src/survival_ability_cast_tests.rs` — an aim is a named cast until done; cancelled and end-refused aims interrupt; other presses and instant abilities leave it.
- `godot/ui-model/tests/forever_action_bars.rs` `action_buttons_show_their_count_checked_state_and_usability` — the action button widgets in the Forever tree.
- `godot/rust/src/account_survival_combat.rs` — `the_account_connection_subscribes_to_every_combat_message`, `combat_messages_reach_the_survivors_state_and_held_attacks_the_host`.
- `godot/rust/src/account_survival_skills.rs` `skills_snapshots_reach_the_session_and_ability_outcomes_the_host` — a started aim reaches the cast state.

## Known gaps (current cycle)

- [ ] The ranged attack field changes `CombatEvent` on the wire. Until `survival-dual-weapon` lands in shared-protocol, build the client with `SIBLING_SHARED_PROTOCOL` pointing at that checkout and run against a server built against the same revision.
- [ ] `SurvivalNoise` is kept but not shown; the spec gives no noise display.
- [ ] Dragging from the Skills tab has no automated test and was not exercised in the live proof (2026-11-15).

## Out of scope

- Server combat rules, ammunition consumption and noise production — game-server `crates/server-survival/src/combat/`.
