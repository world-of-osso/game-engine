# Game mode session

Character select lists characters by game mode (Retail `C_GameRules`: `GetCurrentGameModeRecordID`, `AutoConnectToGameModeRealm`). The server hosts the modes: standard (GameMode.db2 row 8) and survival (server record 100001; game-server `docs/specs/survival-mode.md`). This spec covers the client session and network side. The game mode drawer and its button belong to the character-select UI (`GameModeSelectState`, `CharSelectAction::SelectGameMode`).

## What it must do

- [x] A successful login or registration resets the session to the standard mode and asks the server for its modes (`GameModeListRequest`); the login character list is the standard mode's.
- [x] `GameModeList` replaces the hosted modes; it never changes the current mode, which follows the last character list.
- [x] Selecting a mode sends `SelectGameMode` only for a hosted, enabled mode other than the current one, and only while no other switch is in flight; a failed send leaves nothing pending.
- [x] A `GameModeCharacterList` for the asked-for mode replaces the roster and the current mode; a refused switch keeps both and shows the server's reason.
- [x] `SurvivalRoster` gives the background and world of each listed survivor; leaving survival mode drops them.
- [x] A created survivor (`SurvivalCreateCharacterResponse`) joins the roster only while the survival list is shown; the creation result reaches the create screen either way.
- [x] `SurvivalSession` records the survival world the player entered.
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
- `godot/rust/src/lib.rs` — host arm for the game mode events; `godot/rust/src/game_modes.rs` feeds them to the drawer ([game mode select](game-mode-select.md)).

## Tests asserting this spec

- `godot/session/tests/game_modes.rs` — mode list, selection rules, mode lists and survival details, refused switch, survivor creation, survivor and standard reconnect.
- `godot/rust/src/account_game_modes_tests.rs` — wire messages through `Account::dispatch_message`, failed selection send.
- `godot/session/tests/survival_skills.rs` — snapshot kept and dropped.
- `godot/rust/src/account_survival_skills.rs` tests — skills and ability results through `Account::dispatch_message`.
- `godot/ui-model/tests/character_skills.rs` — groups, ability lines, actions, tabs and list in both presets, abilities and the active toggle.

## Known gaps (current cycle)

- [ ] The protocol revision is shared-protocol `survival/foundation` (`93089d5`); building needs `SIBLING_SHARED_PROTOCOL` pointing at it until it lands. The skills messages are on `survival/wp4` (`3212541`).
- [ ] Survival abilities have no action bar buttons yet; they are used from the Skills tab.

## Out of scope

- The drawer, nav-bar button and promo/tutorial behaviour — character-select UI.
- Survival gameplay HUD — game-server `docs/specs/survival-mode.md` section 19.
