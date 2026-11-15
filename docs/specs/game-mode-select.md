# Character-select game mode selector

The Retail game mode selector on character select (Blizzard_GameModeSelect and the
CharacterSelectNavBar game mode button, as Plunderstorm was shown): the nav bar's MODE
button opens a drawer of logo buttons for the modes the server hosts, Standard and
Survival. Choosing a mode switches the roster to that mode's characters, and character
creation targets the selected mode. State and rendering live in `godot/ui-model`; the
GDExtension routes actions. The session and network side is
[game mode session](game-mode-session.md). How it works:
[game mode select](../wiki/systems/game-mode-select.md).

## What it must do

### Nav bar button

- [x] The MODE button toggles the drawer (`ToggleGameModeDrawer`); it is as wide as its label plus the 28-unit down arrow plus `NavBarButtonWidthBuffer` 70.
- [x] A closed drawer shows the down arrow after the label: `glues-characterselect-icon-arrowdown`, its `-hover` atlas while hovered and `-disabled` while the button is disabled. An open drawer drops the arrow and boxes the button (`SetLockHighlight`).
- [x] While an enabled promo mode was never chosen, entering character select forces the drawer open once and shows the `plunderstorm-new-dot-sm` tutorial badge left of the label (`UpdateGameModeSelectionTutorial`). Choosing a promo mode acknowledges it (`g_newGameModeAvailableAcknowledged`): the badge goes and later visits do not force the drawer. A promo that becomes available later runs the tutorial again. A disabled promo mode never forces it.
- [ ] A press outside the button and drawer (`GLOBAL_MOUSE_DOWN`) and Escape close the drawer; the press still reaches its target.

### Drawer

- [x] The drawer is centred under the MODE button, 20 below it (`SetPoint("TOP", button, "BOTTOM", 0, -20)`), 122 high. Buttons are 244x122 and overlap their neighbour by 24; the `glues-gamemode-bg` nine-slice (UiTextureAtlasElementSliceData 138: 11, 9, 11, 13) is inset 10 on both sides.
- [x] With one mode the drawer shows `WOWLABS_NO_GAME_MODES_FOUND` ("New Game Modes Coming Soon!") at 250 wide instead of buttons, 270 wide in all.
- [x] The selected button shows `glues-gamemode-selectarrow` centred 6 above its top, `glues-gamemode-glw-top`/`-glw-bottom` at its top and bottom, alpha 1 and a 0.9 logo scale. Other buttons have alpha 0.5 and a 0.81 logo scale, and brighten to alpha 1 while hovered.
- [x] Standard (no logo FileDataID or asset) shows this client's expansion logo, `data/glues/common/world-of-osso-logo.ktx2`, fit to the logo height. A FileDataID logo loads `data/textures/<fdid>.blp`; an asset logo loads `data/<asset>`.
- [x] A disabled mode's logo is desaturated; it never becomes selected, stays at alpha 0.5 under the pointer, ignores clicks and declares the `GAME_MODE_DISABLED_TOOLTIP` title with `ANCHOR_BOTTOM`.
- [ ] Character select shows the disabled mode's GlueTooltip while the pointer is over its button. Only frame-declared tooltips show on character select.
- [x] A promo mode's logo shrinks to 82% and rises by half the lost height. Its promo label (the GlobalStrings value of its key, such as `NEW` "New" or `LIMITED_TIME_EVENT`) sits on `glues-gamemode-txtbg` 8 into the logo's bottom, scaled 0.89 unless selected. Two additive copies of the logo pulse 0→1→0 over 0.8 s each way with IN_OUT smoothing while the button is neither selected nor hovered.
- [x] Survival's logo is `data/ui/game_modes/survival_logo.png`, an explicitly labelled placeholder text logo ("PLACEHOLDER · UNVERIFIED") until art exists.

### Selection and roster

- [x] Clicking an enabled mode other than the current one asks the server for it (`Account::select_game_mode`) and marks it selected until the answer. Clicks on the current, a disabled or an unknown mode, or while a switch is in flight, do nothing; a request the session declines leaves the current mode selected and one that cannot be sent shows its error.
- [x] The drawer lists the session's hosted modes (`GameModeList`) in their order, mapping each record's logo FileDataID, logo asset, promo key and enabled state; before the list arrives it knows only Standard.
- [x] The roster becomes the character list the server sends for the asked-for mode; the mode becomes current and the drawer closes. A list for the current mode refreshes the roster; a list for any other mode is ignored.
- [x] A refused switch keeps the current mode and roster, reselects its button and shows the server's error under the drawer until the next request.
- [x] A created character, standard or survivor, is selected when character select returns, so Enter World enters it without a card click. Retail stores its GUID in `CharacterSelect.selectGuid` on `CHARACTER_CREATION_RESULT` (Blizzard_CharacterCreate.lua) and `UpdateCharacterList` selects it (CharacterSelect.lua).
- [x] Survival creation offers and stores customization choices for the survivor's carrier class, the class the server stores it with (Warrior, else Rogue, else Hunter: `survival_carrier_class`, mirroring `server_survival::characters::carrier_class`). Core choices are indices into a class-dependent list, so a survivor reads back exactly what was picked, the same as a standard character with the same picks.
- [x] In the survival list, cards and the line under Enter World read "<race> <background>" from the session's `SurvivalRoster` details, with no level or class (survivors have neither); the race alone until the details arrive. Standard cards read "Level <level> <race> <class>".

### Character creation

- [x] Creating while Survival is current replaces the class grid with six background cards (Medic, Mechanic, Hunter, Builder, Farmer, Militia, in shared-protocol order) with names and descriptions. Each description gives the background's starting skills, kit and signature action (game-server survival spec section 4).
- [x] Customize stays disabled until a background is chosen; the chosen card is marked.
- [x] Creating a survival character sends `SurvivalCreateCharacter` with its name, race, appearance and background and no class. Standard creation is unchanged.

## How it works

- [Game mode select](../wiki/systems/game-mode-select.md)
- [UI system](../wiki/systems/ui-system.md)

## Implementation inventory

- `godot/ui-model/src/game_mode_select.rs` — mode records, selection, tutorial, roster acceptance, button looks and the pulse curve.
- `godot/ui-model/src/ui/screens/game_mode_select_component.rs` — drawer, buttons, promo label, disabled tooltip and the post-sync hover pass.
- `godot/ui-model/src/ui/screens/char_select_top_nav_component.rs` — MODE button label, arrows, tutorial badge and the drawer anchor.
- `godot/ui-model/src/ui/screens/char_select_component.rs` — `GameModeToggle`/`SelectGameMode` actions; mounts the drawer.
- `godot/ui-model/src/ui/screens/char_create_component/survival_backgrounds.rs` — survival backgrounds and their picker.
- `godot/rust/src/game_modes.rs` — drawer actions, Escape and outside-press closing, the session's modes and switch results into the drawer.
- `godot/rust/src/ui/projection.rs` — promo pulse alpha on the projected nodes.
- `godot/rust/src/tooltips.rs` — character-select GlueTooltip.
- `godot/rust/src/scenes/char_create/logic.rs` — survival background step and survival create request.
- `godot/rust/src/ui/game_mode_preview.rs` — offline fixture states.
- `data/ui/game_modes/survival_logo.png` — placeholder Survival logo.

## Tests asserting this spec

- `godot/ui-model/tests/game_mode_select.rs`
- `godot/ui-model/tests/character_select.rs` (`top_navigation_uses_retail_geometry_labels_and_actions`)
- `godot/ui-model/tests/char_create.rs` (survival background cases)
- `godot/ui-model/tests/roster_mapping.rs` (`survival_roster_reads_race_and_background_without_level_or_class`)
- `godot/session/tests/session.rs` (`a_created_character_is_selected`), `godot/session/tests/game_modes.rs` (`a_created_survivor_joins_only_the_survival_list`)
- `godot/rust/src/char_create/tests.rs` (`survival_creation_*`, `standard_creation_ignores_backgrounds_*`, `survivor_and_standard_with_the_same_choices_round_trip_identically`); game-server `crates/server-combat/src/game_modes_tests.rs` (`mode_and_standard_characters_with_the_same_choices_round_trip_identically`)
- `godot/rust/src/game_modes.rs` (`hosted_records_become_drawer_modes_in_order`, `unlisted_session_shows_only_standard`)
- `godot/tests/game_mode_select_capture.gd` — live layout, hover, tooltip and pulse states with crops

## Current proof

- 2026-11-15, engine `11dce02e6` with shared-protocol `93089d5`, against a private game-server `578d45c383` on loopback UDP with a disposable account holding one standard character. The server's list put Standard and Survival in the drawer, and the unacknowledged NEW mode opened the drawer by itself. Choosing Survival showed the empty survival roster and cleared the badge; choosing Standard brought the standard character back. `--run-js-ui-script` clicks drove it through the normal input route. Crops, UI tree dumps and the driver are in `/syncthing/AgentShared/2026-11-15/game-mode-select/live/`.
- 2026-11-15, engine `15e8d8c11` with shared-protocol survival/wp4 `1129ed3`, against a private game-server survival/wp4 `37f85c3e86` with a disposable account that had no characters. A standard character created from the empty roster came back selected ("Level 1 Human Warrior"). After switching to Survival, a Militia survivor came back selected, and its card and the line under Enter World read "Human Militia". Enter World then entered it with no card click: the server logged the survivor entering its world 16 s after creation. Crops are in `/syncthing/AgentShared/2026-11-15/survival-charselect-cards/`.
- 2026-11-15, engine `c1dd98a18` and game-server survival/charselect-cards `aa67410664` (protocol `1129ed3`), on a private server. A standard Human and a survivor Human were created through the Customize dropdowns with the same six picks: the darkest skin (4972), face 15416, hair style 4993, crimson hair (32257), beard 83 and eyes 4143. Both stored the same core selectors and rendered alike at the campsite and in-world. Crops are in `/syncthing/AgentShared/2026-11-15/survival-appearance/`.

## Known gaps (current cycle)

- [ ] Outside-press and Escape closing and the character-select GlueTooltip need a GameClient-level test.

## Out of scope

- Survival logo art: none exists; the placeholder stays until art is provided.
- Retail's realm reconnection dialog while a mode switch is in flight; the drawer shows only the server's error.
