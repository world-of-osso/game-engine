# Scenario progression and tracker

Local Retail definitions drive copy-scoped stage state. Client skins consume the same authoritative replacement snapshot; contracts: [client](../../specs/scenarios.md), [server/data importer](../../../../game-server/docs/specs/scenarios.md).

## Flow

Server scenario definitions join ScenarioStep to CriteriaTree/Criteria and local TDB map/difficulty/faction bindings. Ordinary, unconditional, supported bonus steps (Flags=1) are loaded alongside the main sequence. Existing achievement evaluator supplies event matching, counters, tree completion and criterion labels. Scenario state is separate from character achievement history and keyed by InMap, so re-entering a live copy retains its progress and another copy starts fresh.

The achievement event boundaries notify scenario state for ordinary NPC death, scripted encounter defeat, quest reward and cast/target/skill events. One event evaluates the union of the active main root and unfinished eligible bonus roots, deduplicating a shared criterion ID. Only main-tree completion increments the stage. The index beyond the final main step stops progression. A newly completed step can reference a completion-only TDB quest through DB2 `RewardQuestID`. The server writes the quest in each present copy participant's quest log before it emits quest credit. Quests with unsupported payouts or side effects are not recorded as rewarded. No client criterion, claim, or completion requests exist.

InstanceChannel carries ScenarioProgress. Account dispatch clears on NewWorld/disconnect and applies copy-scoped replacements. ObjectiveTrackerState renders the scenario before quests and suppresses duplicate generic dungeon objectives. Authored Flags0x2 controls numbered-stage suppression. Retail atlas `evergreen-scenario-trackerheader` is resolved through the active skin. `ScenarioStage.bonus_objectives` carries authored optional step IDs, ordered criteria and step completion. The separate BonusObjectiveTracker module appears after achievements and before world quests. Its blocks omit title and POI, show counted captions, and draw one nub/check on the first criterion according to step completion. The same scenario reducer clears both main and bonus state.

## Numbered stage banner

`Blizzard_ScenarioObjectiveTracker.xml` anchors `Name` below `Stage`. `Stage` uses `Game18Font` (18-unit Friz Quadrata) with default middle justification; `Name` uses `GameFontNormal` (12-unit Friz Quadrata with an offset shadow), top justification and two units of line spacing. `UpdateStageBlock` widens `Stage` to 210 units for evergreen and moves that row up eight units when `Name` wraps. The client previously used middle justification and 36-unit rectangles for both, so the name sank in its box and the label never moved up for a wrapped name. The client now measures the name against the authored width and derives its top from the stage row's bottom.

The 83-unit StageBlock reserves the same space below the module header. The evergreen art is a 253×80 region (atlas member 27920, FDID 5735970); Forever 1.60.1.70938 has no set-1 member for that region and renders the same plaque. No art or tracker scale changes.

## Criterion text rendering

`Blizzard_ScenarioObjectiveTracker.lua` uses the nub or check atlas beside the caption; ordinary criteria have no bar. `ObjectiveTrackerLineFont` in `Blizzard_ObjectiveTrackerFonts.xml` has a black offset shadow `(1, −1)` and no outline. Native A/B captures of the same labels isolated Godot's inherited `shadow_outline_size = 1`: its expanded shadows joined across small glyphs. The shared ObjectiveTracker canvas sets that one theme constant to zero and keeps the offset, colour and row art. `godot/tests/objective_tracker_shadow.gd` checks native caption pixels against the authored shadow and verifies that an offset shadow still draws.

## Coverage boundary

Gnomeregan649 has one main stage1176 (normal map90), KillCreature7800, and four optional steps1177–1180, roots36988/36990/36992/36994. DB2 12.1.5.70448 criteria24958–24961 are unconditional KillCreature7361/7079/6235/6229, amount1; the last three NPCs have authored map90 spawns, but Grubbis7361 does not. Optional steps do not form a sequential scenario. A two-stage service test uses explicitly synthetic composition of authentic criterion leaves; it is not proof of an authored two-stage scenario playthrough. Standalone scenario-map population, unsupported scripted/world-state conditions, conditional/superseding bonuses, reward quests with payouts and transition animation/sound remain gaps. Verified 2026-10-11 on private UDP5810: Modern/Forever entry, ordinary spell damage, nonfatal HP priming, ordinary Arcane Explosion1449 finisher, completion and exit; Forever re-entry retained completed copy state. Disposable Mage90 characters30/31 (`fb_scenarios`) used separate copies1/2. This proves death credit and tracker transitions, not a full-health solo fight or authored multi-main-stage playthrough. Modern tracker rectangle260×165 and Forever234.7222×148.9583 independently demonstrate active preset selection. Thirteen inspected PNGs: `/syncthing/AgentShared/2026-10-11/scenarios/`; logs/setup receipts: canonical engine `data/diagnostics/scenarios-2026-10-11/`. Thermaplugg actor texture1018632 lacks a verified asset receipt; targeted Arcane Blast was room-LOS-blocked. No fabricated model or criterion/completion injection was used.

## Bonus tracker native proof — 2026-12-06

VERIFIED on private UDP5810 with matching shared-protocol `65f00d1`, server `d6d9b1b488` and engine `dd71c7aa8`: disposable Mage90 Scenbonus entered normal Gnomeregan copy1. The Forever tracker showed all four authored rows at 0/1. Administrative nonfatal damage reduced Viscous Fallout7079 from 134429 to100 HP without changing its criterion. One ordinary Arcane Explosion1449 cast completed step1178, displayed `1/1 Viscous Fallout defeated` with the green check, and left Thermaplugg's main objective pending. Normal far transfer to map0 cleared the scenario and bonus modules. Server encounter378 independently reached Done. This is a bounded death-credit proof, not full-health solo combat or physical portal traversal. Map90 has no navigation bake in the private ground tree; the proof used a stationary, close-range finisher.

Four 1280×720 captures and two 3× crops: `/syncthing/AgentShared/2026-12-06/scenario-bonus/`. Visual inspection: the Bonus Objectives header uses the same Forever secondary header art as Dungeon, four captions are distinct and fully visible, the completed icon replaces only the Viscous Fallout nub, and the completed caption dims. The main banner and pending nub remain visible. No Modern capture. Private IPC receipts and runtime logs: `/home/osso/.worktrees/logs/scenario-bonus-proof/`. Targeted tests: protocol bincode round trip1/1, server scenario3/3, Forever registry2/2, actual UDP1/1, account reducer1/1.

## End Time two-stage selection — 2026-12-07

VERIFIED from local Retail 12.1.5.70448 and the TDB map binding: End Time547 on heroic map938 uses main steps987 and989. The first root contains an `Any` node with amount2 over four distinct Echo kill leaves. Three of those Echoes have authored heroic spawns in the running world catalog. The second root requires Murozond54432 and references quest35358. Its authored reward has no payout; persistence, not a fabricated toast, is the proof point. The [server contract](../../../../game-server/docs/specs/scenarios.md#selected-local-slices) lists the exact row identifiers.

VERIFIED by targeted server tests: early Murozond credit does not count, a duplicate Echo does not advance the stage, and two distinct Echoes activate Murozond. A separate test uses the creature-death boundary and reopens redb to confirm quest35358 for both present copy participants, not a second copy. That test does not prove that the dungeon is fully traversable in the client.

## Sources

- [Scenario implementation](../../../../game-server/crates/server-combat/src/scenario.rs), [achievement evaluator](../../../../game-server/crates/server-combat/src/achievement_catalog.rs)
- [Client reducer](../../../godot/ui-model/src/scenario_progress.rs), [tracker](../../../godot/ui-model/src/ui/screens/objective_tracker_component.rs)
- TrinityCore `ea5113cce9d3317cd9e65ea48f16608c0b0a5c17` `src/server/game/Scenarios/Scenario.cpp:58–86,130–142,178–216,252–279,320–338`; bonus flags and related/superseding fields in `DB2Structure.h`/`DBCEnums.h`.
- Gethe `wow-ui-source`, Retail `Blizzard_ObjectiveTracker/Blizzard_BonusObjectiveTracker.lua:236–332`, `Blizzard_ObjectiveTrackerManager.lua:193–206`, `Blizzard_ObjectiveTrackerAnimTemplates.xml`, `Blizzard_ScenarioObjectiveTracker.lua/.xml` and `Blizzard_Fonts_Shared/Shared/{GameFonts,FontStyles,Fonts}.xml`; cross-checked against the local Retail and Forever UI exports (`90803b8a`) and their `UiTextureAtlas*` tables.

## See Also

- [[boss-encounters]] — scripted boss credit uses its established completion boundary.
