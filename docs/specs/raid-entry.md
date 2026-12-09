# Raid entry and saved-instance UI
Retail Mainline raid entry uses the [server raid contract](../../../game-server/docs/specs/raid-entry.md) and existing InstanceInfo/SetSavedInstanceExtend transport. Both skins share the same element inventory and behavior.

## What it must do
- [x] Player portrait right-click opens the Retail difficulty submenus. Raid Difficulty has Normal/Heroic/Mythic, then Legacy Raid Size10/25; primary Normal/Heroic maps the legacy size to normal/heroic as Retail UnitPopup.lua SetRaidDifficulties does. Mythic disables legacy size.
- [x] Difficulty changes are disabled inside instances and for non-leader group members; server remains authoritative.
- [x] Raid Info shows authentic map/difficulty names, reset countdown, expired state and extension marker; selection enables Extend/Cancel Extension/Reactivate according to the existing lock and DB2 extension flag.
- [x] The separate, unbound-by-default Raid keybind opens Social on Raid from a closed window or a different tab. Pressing it with Raid selected closes Social. `O` retains its existing Social action.
- [x] Raid Info opens beside the Raid tab. Switching tabs or closing Social dismisses Raid Info.
- [x] The side panel shows the localized `RAID_INFORMATION` title.
- [ ] The Raid Info button is enabled when the character has saved instances and toggles the panel without closing Social.
- [x] `/raidinfo` opens Social on Raid and shows Raid Info, including when there are no saves. The Raid Info close button dismisses only Raid Info; Escape keeps the normal close-all behavior.
- [x] Raid Info requests current saves. Large saved lists remain scrollable.
- [x] Both Modern and Forever skins use these same controls; Forever changes art only.

## How it works
- [Native implementation and portal ownership](../wiki/systems/raid-entry.md). Local Retail Blizzard_UnitPopup/Mainline/UnitPopup.lua and Blizzard_RaidFrame/Mainline/RaidInfoFrameSocialView.lua/XML define selection and row behavior.

## Implementation inventory
- `godot/ui-model/src/raid_info.rs`: catalog, saved-row state and rendering.
- `godot/rust/src/{raid_info,unit_menu,account,chat}.rs`: native UI and network actions.
- `godot/network/src/lib.rs`: receive raid difficulty updates.

## Tests asserting this spec
- `godot/ui-model/tests/raid_entry.rs`.
- `godot/tests/raid_tab_opener_live.gd`: native key, tab, chat and Raid Info behavior on a private realm.
- `godot/rust/src/account_dungeonclient_tests.rs`.
- [Server actor-set source tests](../../../game-server/scripts/tests/test_raid_encounters.py).
- [Server multi-actor death-credit tests](../../../game-server/crates/server-combat/src/scripted_ai/tests/multi_boss_credit.rs).

## Known gaps (current cycle)
- [x] Two-account Modern/Forever native frame/menu/portal/reset proof recorded.
- [ ] The all-actor death mechanism has tests for Four Horsemen and Theralion/Valiona. The corrected generator accepts eight sets with encounter-specific evidence and reports other multi-actor groups as gaps; historical sources do not prove current Retail event timing.
- [ ] VERIFIED (read-only runtime query, 2026-11-08): `raid_encounter_creature` has 520 rows after the lead removed 35 previously published actor rows. The corrected generator retains the remaining 24 rows and does not emit the removed sets. See the [server source-gap census](../../../game-server/docs/wiki/systems/raid-entry.md#multi-actor-source-census--2026-11-08).

## Out of scope
Raid encounter mechanics and rewards.

## Portal terrain ownership
`NewWorld` selects the destination map; `LoadTerrain` only bootstraps an empty world or refreshes tiles of the selected map. Late terrain hints from the departure map must not replace the destination. Native portal replay reproduced Loading(409) with fully loaded Azeroth terrain, no pending assets, and no failures after a back-to-back portal transfer. The stale map hint is rejected explicitly at the client protocol boundary, not substituted with another map.
