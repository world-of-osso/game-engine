# Game mode session

Character select lists characters by game mode (Retail `C_GameRules`: `GetCurrentGameModeRecordID`, `AutoConnectToGameModeRealm`). The server hosts the modes: standard (GameMode.db2 row 8) and survival (server record 100001; game-server `docs/specs/survival-mode.md`). This spec covers the client session and network side. The game mode drawer and its button belong to the character-select UI (`GameModeSelectState`, `CharSelectAction::SelectGameMode`).

## What it must do

- [x] A successful login or registration receives the standard character list and asks the server for its modes (`GameModeListRequest`). After login, ordinary character-select startup and world logout request the account's last confirmed non-standard mode before revealing the roster; the standard list is not shown in between. Explicit named/world-entry startup shortcuts retain their requested roster.
- [x] Store the last successfully selected or entered mode in the existing account/realm `ui_layout.ron`, independently of character and layout. A missing setting uses Standard. If the server refuses the remembered mode, show its error and the authenticated Standard roster without overwriting the preference.
- [x] `GameModeList` replaces the hosted modes; it never changes the current mode, which follows the last character list.
- [x] Selecting a mode sends `SelectGameMode` only for a hosted, enabled mode other than the current one, and only while no other switch is in flight; a failed send leaves nothing pending.
- [x] A `GameModeCharacterList` for the asked-for mode replaces the roster and the current mode; a refused switch keeps both and shows the server's reason.
- [x] `SurvivalRoster` gives the background and world of each listed survivor; leaving survival mode drops them.
- [x] A created survivor (`SurvivalCreateCharacterResponse`) joins the roster only while the survival list is shown; the creation result reaches the create screen either way.
- [x] `SurvivalSession` records the survival world the player entered. Once the world is visible, its name appears once in the Retail `ZoneTextFrame` position/style and fades out on the Retail 0.5 s / 1 s / 2 s schedule. Loading does not consume this display time; standard entry does not trigger this banner.
- [x] `SurvivalSkills` keeps the survivor's latest skills, abilities and recipes; entering the world with a character or logging in again drops them, so a standard character has none. `SurvivalAbilityResult` reaches the host; `Account::send_survival_ability` sends `SurvivalAbility` with the current target on `SurvivalChannel`.
- [x] A survivor's Character frame shows Character and Skills tabs (game-server `docs/specs/survival-mode.md` sections 4 and 19); Reputation and Currency keys open Skills for a survivor.
- [x] A survivor that loses its connection in the world reconnects through the survival list: the login list (standard) is never used to pick the character; the client asks for the survival list and enters the same character from it. Standard characters reconnect from the login list as before.
- [x] The network bridge receives `GameModeList`, `GameModeCharacterList`, `SurvivalCreateCharacterResponse`, `SurvivalRoster` and `SurvivalSession`. Survival creation goes out on `SurvivalChannel`; game mode messages ride `AuthChannel`.

## How it works

- `game_engine_session::GameModes` (`session.game_modes`) holds the hosted modes, the current and pending mode, survivor details and the survival session. `Account` routes the messages and turns `SessionEffect::RequestGameModes` / `SelectGameMode` into sends.
- The host gets `AccountEvent::GameModesChanged` and `AccountEvent::GameModeCharacters { mode_id, error }` for the drawer state, followed by `RosterChanged` for the roster.

## Implementation inventory

- `godot/session/src/game_modes.rs` — mode state and transitions.
- `godot/session/src/lib.rs` — login/registration reset, reconnect into a non-standard mode, effects.
- `godot/rust/src/account_survival_skills.rs` — `SurvivalSkills` / `SurvivalAbilityResult` routing and `send_survival_ability`.
- `godot/rust/src/character_frame/survival_skills.rs` — the Skills tab's view, clicks and refused-ability errors; `godot/ui-model/src/character_frame/skills.rs` — the tab's frames (Classic SkillFrame, Forever Camelot SkillsFrame).
- `godot/rust/src/account.rs` — message routing, `select_game_mode`, `send_survival_create_character`, effect sends.
- `godot/network/src/lib.rs` — bridge subscriptions.
- `godot/rust/src/survival_zone_text.rs`, `godot/ui-survival/src/zone_text.rs` and `godot/ui-model/src/survival_zone_text.rs` — world-entry banner, from Mainline `ZoneText.xml`, `ZoneText.lua`, `GameFontStyles.xml` and `GameFonts.xml`.
- `godot/rust/src/lib.rs` — host arm for the game mode events; `godot/rust/src/game_modes.rs` feeds them to the drawer ([game mode select](game-mode-select.md)).

## Tests asserting this spec

- `godot/session/tests/game_modes.rs` — mode list, selection rules, mode lists and survival details, refused switch, survivor creation, survivor and standard reconnect, remembered roster after logout and fresh session login.
- `godot/core/src/ui_layout_data.rs` tests — last-mode round trip, account isolation and preservation of window positions.
- `godot/tests/game_mode_remembered.gd` — three private UDP client processes: Survival world logout, saved-token startup in Survival and switch to Standard, saved-token startup in Standard.
- `godot/rust/src/account_game_modes_tests.rs` — wire messages through `Account::dispatch_message`, including the banner event with the server world name, and failed selection send.
- `godot/ui-model/src/survival_zone_text.rs` — fade-in, hold, fade-out and expiry.
- `godot/session/tests/survival_skills.rs` — snapshot kept and dropped.
- `godot/rust/src/account_survival_skills.rs` tests — skills and ability results through `Account::dispatch_message`.
- `godot/ui-model/tests/character_skills.rs` — groups, ability lines, actions, tabs and list in both presets, abilities and the active toggle.

## Current proof

- VERIFIED, 2026-12-02, engine implementation `027926552`, server `d8c7d01439`, private UDP5862: all three `game_mode_remembered.gd` phases passed. The in-world Forever Militia returned to the Survival roster without revealing Standard; the persisted mode was 100001. A fresh saved-token process reopened Survival and switched to Standard (8); a third fresh process reopened Standard. The inspected 4800×2700 capture uses the existing Forever art-only preview after the real logout/roster assertions. `/syncthing/AgentShared/2026-12-02/game-mode-remembered/forever-survival-after-logout-3x.png`.
- 2026-11-15, engine `0b9bddd7a` (+ shared-protocol `1129ed3`), private game-server `37f85c3e86` on loopback UDP 5844 with a fresh account, Forever skin, 1280×720. Character select switched to Survival, the background picker created a Militia survivor, the survivor entered Stormwind Countryside at Goldshire, and the Character frame's Skills tab showed Militia's starting levels (Firearms 2, Blunt 1, Athletics 1), the selected skill's detail, the collapsed groups and the abilities. Clicking Sprint switched it on through the server's ability pipeline (the row shows the active highlight from the next `SurvivalSkills`). Captures, 3× crops and the reference crops are in `/syncthing/AgentShared/2026-11-15/survival-wp4/`; the driver and server log are in `data/diagnostics/survival-wp4/`.

## Known gaps (current cycle)

- [ ] The protocol revision is shared-protocol `survival/foundation` (`93089d5`); building needs `SIBLING_SHARED_PROTOCOL` pointing at it until it lands. The skills messages are on shared-protocol `survival/wp4` (`3212541`, merged with `survival/wp2` at `1129ed3`).
- [ ] Survival abilities have no action bar buttons yet; they are used from the Skills tab.

## Out of scope

- The drawer, nav-bar button and promo/tutorial behaviour — character-select UI.
- Survival gameplay HUD — game-server `docs/specs/survival-mode.md` section 19.
