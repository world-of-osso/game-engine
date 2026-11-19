# Scenario progression and tracker

Local Retail definitions drive copy-scoped stage state. Client skins consume the same authoritative replacement snapshot; contracts: [client](../../specs/scenarios.md), [server/data importer](../../../../game-server/docs/specs/scenarios.md).

## Flow

Server scenario definitions join ScenarioStep to CriteriaTree/Criteria and local TDB map/difficulty/faction bindings. Only ordinary, unconditional, supported main steps are enabled; bonus steps do not advance the main stage. Existing achievement evaluator supplies event matching, counters, tree completion and criterion labels. Scenario state is separate from character achievement history and keyed by InMap, so re-entering a live copy retains its progress and another copy starts fresh.

The achievement event boundaries notify scenario state for ordinary NPC death, scripted encounter defeat, quest reward and cast/target/skill events. Successful active-tree completion increments the stage once; the index beyond the final main step produces completion. No client criterion or completion requests exist.

InstanceChannel carries ScenarioProgress. Account dispatch clears on NewWorld/disconnect and applies copy-scoped replacements. ObjectiveTrackerState renders the scenario before quests and suppresses duplicate generic dungeon objectives. Authored Flags0x2 controls numbered-stage suppression. Retail atlas `evergreen-scenario-trackerheader` is resolved through the active skin.

## Numbered stage banner

`Blizzard_ScenarioObjectiveTracker.xml` anchors `Name` below `Stage`. `Stage` uses `Game18Font` (18-unit Friz Quadrata) with default middle justification; `Name` uses `GameFontNormal` (12-unit Friz Quadrata with an offset shadow), top justification and two units of line spacing. `UpdateStageBlock` widens `Stage` to 210 units for evergreen and moves that row up eight units when `Name` wraps. The client previously used middle justification and 36-unit rectangles for both, so the name sank in its box and the label never moved up for a wrapped name. The client now measures the name against the authored width and derives its top from the stage row's bottom.

The 83-unit StageBlock reserves the same space below the module header. The evergreen art is a 253×80 region (atlas member 27920, FDID 5735970); Forever 1.60.1.70938 has no set-1 member for that region and renders the same plaque. No art or tracker scale changes.

## Criterion text rendering

`Blizzard_ScenarioObjectiveTracker.lua` uses the nub or check atlas beside the caption; ordinary criteria have no bar. `ObjectiveTrackerLineFont` in `Blizzard_ObjectiveTrackerFonts.xml` has a black offset shadow `(1, −1)` and no outline. Native A/B captures of the same labels isolated Godot's inherited `shadow_outline_size = 1`: its expanded shadows joined across small glyphs. The shared ObjectiveTracker canvas sets that one theme constant to zero and keeps the offset, colour and row art. `godot/tests/objective_tracker_shadow.gd` checks native caption pixels against the authored shadow and verifies that an offset shadow still draws.

## Coverage boundary

Gnomeregan649 has one main stage1176 (normal map90), KillCreature7800. Its four bonus steps are not synthesized into a sequential scenario. A two-stage service test uses explicitly synthetic composition of authentic criterion leaves; it is not proof of an authored two-stage scenario playthrough. Standalone scenario-map population, unsupported scripted/world-state conditions, bonus tracker, reward quests and transition animation/sound remain gaps. Verified 2026-10-11 on private UDP5810: Modern/Forever entry, ordinary spell damage, nonfatal HP priming, ordinary Arcane Explosion1449 finisher, completion and exit; Forever re-entry retained completed copy state. Disposable Mage90 characters30/31 (`fb_scenarios`) used separate copies1/2. This proves death credit and tracker transitions, not a full-health solo fight or authored multi-main-stage playthrough. Modern tracker rectangle260×165 and Forever234.7222×148.9583 independently demonstrate active preset selection. Thirteen inspected PNGs: `/syncthing/AgentShared/2026-10-11/scenarios/`; logs/setup receipts: canonical engine `data/diagnostics/scenarios-2026-10-11/`. Thermaplugg actor texture1018632 lacks a verified asset receipt; targeted Arcane Blast was room-LOS-blocked. No fabricated model or criterion/completion injection was used.

## Sources

- [Scenario implementation](../../../../game-server/crates/server/src/scenario.rs), [achievement evaluator](../../../../game-server/crates/server/src/achievement_catalog.rs)
- [Client reducer](../../../godot/ui-model/src/scenario_progress.rs), [tracker](../../../godot/ui-model/src/ui/screens/objective_tracker_component.rs)
- Gethe `wow-ui-source`, Retail `Blizzard_ObjectiveTracker/Blizzard_ScenarioObjectiveTracker.lua/.xml` and `Blizzard_Fonts_Shared/Shared/{GameFonts,FontStyles,Fonts}.xml`; cross-checked against the local Retail and Forever UI exports (`90803b8a`) and their `UiTextureAtlas*` tables.

## See Also

- [[boss-encounters]] — scripted boss credit uses its established completion boundary.
