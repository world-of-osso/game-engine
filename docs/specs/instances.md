# Map transfers, WMO-only maps and dungeon difficulties (client)

> `cargo test --bin game-engine` selectors below name tests deleted with the [retired Bevy client](godot-conversion.md#retired-bevy-client-user-decision-2026-10-02).

Leaving one map for another, loading dungeons made of a single WMO, picking the dungeon difficulty and seeing saved instances. Contract: shared-protocol `protocol/transfer_messages.rs` (`NewWorld`, `WorldPortAck`, `TransferAborted`), `protocol/instance_messages.rs` (difficulty, locks). Server rules: game-server `docs/specs/instances.md`.

## What it must do

### Map transfer
- [x] `NewWorld { map_id, map_directory, position, facing }` (Retail `SMSG_NEW_WORLD`) despawns the old map's terrain tiles and global WMO, sets the streamed map to `map_directory`, puts the local player at `position` facing `facing`, and shows the loading screen. The old map's units leave through replication (the server hides them).
- [x] Once the new map has loaded the client sends one `WorldPortAck` (`CMSG_WORLD_PORT_RESPONSE`), still behind the loading screen; never in the frame `NewWorld` is read.
- [x] The loading screen stays until the local player's replicated `WorldArrival` count exceeds the one it had at `NewWorld`: the server raises it in the replication tick that sends the destination's creatures, whose models spawn as they are replicated, so the first in-world frames do not load them.
- [x] `TransferAborted` shows its Retail GlobalStrings text in UIErrorsFrame ("Transfer Aborted: instance is full", "Transfer Aborted: instance not found", "Map cannot be entered at this time.", "Heroic difficulty mode is not available for %s.", "You are already locked to %s."), `%s` the `Map.db2` name.
- [x] Logging in on another map loads that map: `LoadTerrain.map_name` is the map's directory (`kalimdor`, `stormwindjail`).
- [x] An open `CONFIRM_SUMMON` offer shows again after a loading screen with the time left.

### WMO-only maps (WDT MPHD flag 0x1)
- [x] The map's WDT (`world/maps/<dir>/<dir>.wdt`) naming a global WMO in its MODF makes the map that one WMO: no ADT tiles stream; the WMO spawns at its origin-relative placement (`shared::ground::global_wmo_placement_position`; Stockade WDT 791060 → WMO 108631 at 0,0,0).
- [x] Loading completes when the global WMO has spawned; a WMO that fails shows "Terrain failed to load".
- [x] WMO floors are the map's only ground: no terrain is waited for (the character falls when no floor supports it), and the camera is not clamped to a terrain height (the WMO walls bound it).

### Dungeon difficulty and saved instances
- [x] Difficulty names and flags come from `Difficulty.csv`, map names from `Map.csv` (quoted multi-line fields), lock extension flags from `MapDifficulty.csv` (build 69933, `data/db2/12.1.0.69933/`).
- [x] The player frame's right-click menu (`UnitPopupMenuSelf`) has "Dungeon Difficulty" (`UnitPopupDungeonDifficultyButtonMixin`), opening a submenu of Normal, Heroic and Mythic radios (`PLAYER_DIFFICULTY1/2/6`, difficulty 1/2/23; `common-dropdown-tickradial`, the current one `common-dropdown-icon-radialtick-yellow`). Clicking one sends `SetDungeonDifficulty` (`SetDungeonDifficultyID`). Inside an instance, or in a group for a non-leader, the radios are grey and do nothing (`DifficultyUtil.IsDungeonDifficultyEnabled`).
- [x] `DungeonDifficultySet` records the difficulty; a change prints "Dungeon Difficulty set to %s." (`ERR_DUNGEON_DIFFICULTY_CHANGED_S`) as a system line, the login value prints nothing.
- [x] `WorldServerInfo` records the copy's difficulty (`GetInstanceInfo`) and asks for the saved instances (`RequestRaidInfo`); so do `InstanceSaveCreated` ("You are now saved to this instance") and `RaidInstanceMessage` Expired ("Your instance lock for %s has expired."). `InstanceReset` prints "%s has been reset.", `InstanceResetFailed` `INSTANCE_RESET_FAILED*`.
- [x] Inside an instance the minimap shows `MinimapCluster.InstanceDifficulty` (TOPRIGHT, 15 px under the cluster top): `ui-hud-minimap-guildbanner-background-top` and `-border-top` with the `normal`/`heroic`/`mythic-large` texture of the difficulty's flags (displayMythic 0x80; heroic-style 0x01 or displayHeroic 0x40; else Normal) over the number of players in the copy; hidden on continents.
- [ ] Historical Bevy UI (not native proof): the FriendsFrame Raid tab has a "Raid Info" button (`RaidFrameRaidInfoButton`, enabled with saved instances; opening the tab sends `RequestRaidInfo`) that toggles `RaidInfoFrame` beside the frame: "Raid Information", "Your saved raid instance status.", a row per lock (gold map name, difficulty name, `SecondsToTime` time left counting down, "Expired" in grey, "Extended"), Extend button ("Extend Raid Lock", "Remove Raid Lock Extension" when extended, "Reactivate Raid Lock" when expired; disabled without a selection or for `DisableLockExtension` difficulties) sending `SetSavedInstanceExtend`, and Close.

### Instance leave (Retail UnitPopup)
- [x] The server sends `WorldServerInfo.leave_kind` for an active follower-dungeon run or a Delve map; the client shows the matching leave label only while grouped.
- [x] Selecting `Leave Instance Group` sends `LeaveInstance` on `InstanceChannel`; the server ends the follower run, removes the player from its group, despawns followers and transfers the player to the saved origin.
- [x] Selecting `Leave Delve` sends the same request and transfers the grouped player to the Delve's outside exit.
- [x] The SELF/PARTY/TARGET structure follows the [group-frame menu contract](group-frames.md#menus-retail-unitpopup) and [Raid Target Icons contract](raid-target-icons.md). Show only supported actions; never add no-op entries.
- [ ] Delve map classification is INFERRED from local `Map.csv`: Fungal Folly 2664 has `Flags_2` bit `0x100`; Warfronts 2111 and a non-Delve dungeon do not. The Retail API uses `IsPartyWalkIn`; this data mapping is not verified against that API.

### Entrance difficulty bar (Godot client)
The Plumber addon's "Instance Difficulty Selector" (`Modules/RaidCheck`; Retail has no built-in bar). Research: `data/diagnostics/handoff/entrancepicker.md`; art: Plumber's `DifficultySelector.png` and `LoadingIndicator32.tga` in `data/reference/plumber/` (user-approved). No new protocol: `SetDungeonDifficulty`, `DungeonDifficultySet`, `RequestRaidInfo` and `InstanceInfo` carry it.
- [x] Entrances are `JournalInstanceEntrance.db2` world positions (FDID 5228481) of `JournalInstance.db2` instances (FDID 1237438, enUS copy), exported from local CASC 69933 by `scripts/export_db2_csv.py`; only dungeons (`Map.InstanceType` 1) are kept (Stockade: JournalInstance 238 "The Stockade", map 34, entrance (-8761.85, 848.56, 87.81) on map 0).
- [x] The bar shows while the nearest dungeon entrance on the player's map is under 31 yards away in 2D (height ignored); the check reruns every 0.5 s within 60 yards, else every 1 s. On another map (inside the dungeon) no entrance matches and it hides.
- [x] It lists Plumber's dungeon difficulties in its order, Normal 1, Heroic 2, Mythic 23, that the map has a `MapDifficulty.db2` row for (Stockade: Normal only; Deadmines: Normal, Heroic, not Timewalking 24). An instance with none shows no bar.
- [x] Each button reads `"(MaxPlayers) Name"` from `Difficulty.db2` ("(5) Normal"), then two spaces and `(killed/total)`: total the map's `DungeonEncounter.db2` bosses of `DifficultyID` 0 or that difficulty (Stockade Normal 3, Deadmines Heroic 6), killed those whose `Bit` is set in the locked `InstanceInfo` lock of that map and difficulty; the count is `c6c6c6`, `f55a4f` once all are killed.
- [x] Layout (Plumber `Def`): the instance name (14 px Friz, OUTLINE, (0.9, 0.81, 0.67)) centred at 40 px from the top; a 48 px bar below it, 20 px caps and a stretched centre; buttons `max(128, round(label + 32))` wide, 32 tall, 4 apart, 20 px in from the bar ends; a 1200x400 radial shadow at 0.65 behind.
- [x] The player's dungeon difficulty, when offered, is white and boxed in the gold box (16 px caps overhanging the button by 6 px, the bar's height); other labels are gold (1, 0.82, 0). With a difficulty the instance lacks nothing is boxed.
- [x] The bar, shadow and unselected buttons sit at alpha 0.5 and rise to 1 (+5/s, back at -2/s) while the pointer is within bar width + 64 by 128 px of the frame's centre; the selected button and the box stay at 1. A hovered button turns white over an additive gold glow at 0.5.
- [x] The frame fades in at +5/s and out at -2/s. The first show asks for the saved instances (`RequestRaidInfo`).
- [x] Clicking another difficulty sends `SetDungeonDifficulty` and shows the 16 px spinner on that button (-720° over 2 s, then hidden); the server's `DungeonDifficultySet` hides it and slides the box to the new button (`x += dt * 12 * (to - x)`, snapping within 1 px). Clicking the selected one sends nothing.

## Gaps
- Entrance bar: no difficulty tooltip (boss Available/Defeated rows, "Instance difficulty cannot be changed at this time."), no title tooltip or Alt+Right-click reset, no label press offset, no Edit Mode position; raids are not offered by this dungeon-only bar; the [Retail raid menu](raid-entry.md) owns raid selection; the group-leader rule is not applied (the client has group state; this addon bar still needs its own leader gating), so a party member's click is refused by the server only; Plumber's 13 `instancePos` overrides and extra pins (Karazhan side entrance, Deadmines on Westfall) and the indoors-only rule are not ported; UI units are screen pixels, not Retail's 768-unit UIParent scale.
- The loading screen is the generic one; `Map.db2` LoadingScreenID art is not used.
- Zone name and minimap show stale or "Unknown" data inside a WMO-only map (no WMO area lookup).
- Party members outside the interest radius, or on another map, cannot be targeted, so a summon cannot be started for them from the client.
- The unit menu now uses Retail menu primitives for headings, dividers and submenu rows; full pixel and interaction parity is not yet qualified. Difficulty submenus open on click, not on hover. Reset All Instances is not implemented. RaidInfoFrame still lacks its full ButtonFrameTemplate parity, the `INSTANCE_LOCK` confirmation popup is not implemented, and the instance banner has no tooltip.

## Live evidence (2026-09-26)
Headless clients on an own :5081 server, screenshots in `data/diagnostics/instances-20260926/`: Stockade entrance (`01`) → inside map 34 (`03`) → loading screen on the exit (`04`) → Stormwind (`05`); grouped players visible to each other inside (`06`), a solo player's copy empty (`07`); Kalimdor terrain and NPCs after a transfer (`12`); the summon offer re-shown after the transfer (`12`, `15`).

## Tests asserting this spec
`cargo test --bin game-engine networking_transfer` (NewWorld to map 34, one ack once the map loaded, the loading screen held until the WorldArrival count rises, aborted text), `cargo test --lib world_arrival` (count mirrored), `networking_instance` (difficulty change line, WorldServerInfo, save/reset/expiry lines, lock list), `unit_frames` (Dungeon Difficulty submenu picks Heroic, disabled in a Heroic copy), `friends_frame` (Raid Info rows, extend texts and requests), `instance_banner` (minimap banner textures and count); `cargo test --lib instance_state` (catalog names, banner flags, SecondsToTime, enable rule), `game_state` (WMO-only loading), `collision` (WMO-only ground), `camera_follow` (camera below the world origin on a WMO-only map), `summon_popup` (offer after a loading screen); `cargo test --lib wdt::` (Stockade WDT global WMO). Entrance bar (from `godot/`): `cargo test -p game-engine-ui-model dungeon_entrance` (Stockade/Deadmines tables, 31 yd and recheck rules, choices, killed counts), `cargo test -p game-engine-godot --lib entrance_bar` (Plumber geometry, art rects, box, colours, hover glow, stable buttons, draw order); live `godot/tests/entrance_difficulty_bar.gd` on :5000 as fb_stockade/Fbstockade at the Stockade entrance (bar with "The Stockade" and "(5) Normal (0/3)", Heroic unboxed, click → spinner → Normal boxed, second click inert, hidden on the room floor at 36.8 yd, back at 27–29 yd; captures in `data/diagnostics/entrancebar-20260928/`).

Native Raid Info/menu behavior and proof are owned by [raid entry](raid-entry.md); the general FriendsFrame/Raid tab is not converted.
