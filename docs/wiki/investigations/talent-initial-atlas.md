# Initial specialization talent atlas

VERIFIED, SOURCE: The native Talents page builds a class/spec atlas name from its `TalentView` and treats a missing atlas region as a hard error. VERIFIED, LOCAL DB2: Shaman Initial is specialization 1444 (class 7, `OrderIndex` 4); Elemental is specialization 262.

## Content

### Root cause

VERIFIED, REPRODUCTION: A level-1 Shaman (race 96, class 7) reached `page_contents` and panicked when `retail_atlas` could not resolve `talents-background-shaman-initial`. The source-derived key is built from the class/spec names, and `retail_atlas` uses `expect("talent atlas art skin")`.

VERIFIED, ATLAS TABLES: The local Retail and Forever tables have no `talents-background-shaman-initial` member; the Elemental, Enhancement and Restoration Shaman backgrounds are present. The regression test checks the Forever lookup and authored Elemental texture FDID 4631381.

INFERRED, LIVE: The level-1 character's active spec was Initial 1444. The server chooses the `OrderIndex` 4 Initial spec below level 10, and the local Shaman row is ID 1444, class 7, `OrderIndex` 4; the native client IPC output does not expose the active spec ID.

### Fix

VERIFIED, CODE: `GameClient::load_spellbook_talents` checks the catalog's `initial` flag before it loads a `TalentView`, then returns `None` for Initial. `load_talent_view` rejects a direct Initial load with an explicit error, and the Talents page shows `Talents unlock at level 10` while spec activation is locked.

VERIFIED, FAIL-FAST: Playable-spec background resolution still requires authored atlas art; no blank texture, alternate spec, or fallback atlas was added.

### Verification — 2026-11-13

VERIFIED, TEST: `shaman_initial_spec_shows_unlock_state_and_elemental_background_is_authored` passes 1/1 (74 filtered) through the engine test helper. It checks Shaman class 7/Initial 1444, explicit Initial load failure, the unavailable-page text and absent background, then Shaman Elemental 262 and its Forever texture source/file.

VERIFIED, FOREVER LIVE: Normal `--screen inworld --char` startup on private UDP 127.0.0.1:5993 reached the level-1 Shaman. JS automation opened Talents; the UI tree and inspected screenshot show `Talents unlock at level 10`, with no `TalentSpecBackground` node and no panic.

VERIFIED, FOREVER LIVE: At level 10, JS automation activated Shaman Elemental 262 through the Specialization tab, then opened Talents. The UI tree reports `TalentClassName` Shaman, `TalentSpecName` Elemental and `TalentSpecBackground` FDID 4631381; the inspected screenshot shows the authored background.

VERIFIED, ENVIRONMENT: The first normal startup was rejected with `Client and server protocols differ (message registry).` Rebuilding the private server against the same local shared-protocol commit as the client removed this mismatch; it was not a client-code fix.

## Sources

- [Talents contract](../../specs/talents.md) — Initial availability and no-fallback requirements.
- [Initial metadata mapping](../../../godot/core/src/game/spell_catalog/tabs.rs) — `OrderIndex` 4 marks a specialization Initial.
- [Production talent loading](../../../godot/rust/src/spells/spellbook.rs), [talent model](../../../godot/ui-model/src/talents.rs), and [page rendering](../../../godot/ui-player-spells/src/ui/screens/spellbook_frame_component/talents_page.rs).
- [Regression test](../../../godot/ui-player-spells/tests/talents.rs).
- Game-server source: `crates/server-combat/src/class_progression.rs` (`resolve_spec` and `SPEC_UNLOCK_LEVEL`).
- Redacted live evidence: `/home/osso/.worktrees/logs/talents-page-panic-2026-11-12/` (`baseline-root-cause.txt`, `level1-initial-ui.txt`, `level10-elemental-ui.txt`, and both inspected Forever screenshots).

## See Also

- [[talents]] — current talent graph, rendering and server wiring.
- [[talents-ui]] — historical Bevy implementation and its retired-client boundary.
