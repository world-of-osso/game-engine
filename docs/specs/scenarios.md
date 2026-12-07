# ScenarioObjectiveTracker

Retail Mainline owns behavior and elements for both Modern/Forever. Forever supplies art only.

Server copy-scoped ScenarioProgress replaces the current scenario and clears it outside supported scenario copies. Current stage, title, criteria counters and completion are authoritative. Character achievement history never initializes a scenario run. NewWorld/disconnect clears client state; late snapshots from another map/copy are rejected.

The tracker appears before quests, replacing the generic dungeon objective list when a scenario snapshot exists. Header uses Scenario.Name except Type3 (dungeon display), which uses `Dungeon`. Stage block uses Retail evergreen scenario header art, current numbered stage or `Final Stage`, stage name and criterion check/nub rows. Objective captions use the Retail offset shadow without a shadow outline. Scenario.Flags bit0x2 suppresses numbered stage text and displays the stage title alone. CurrentStage>NumStages shows `Dungeon Complete!` for Type3, otherwise `Completed!`, and hides criteria.

For a numbered stage, center the label vertically in its Retail 18-unit row. Start the row 18 units below the banner top when the stage name fits on one line, or 10 units below when it wraps. Top-align the name in its 172×28-unit rect, four units below the label. Both rows stay within the banner. `godot/tests/scenario_stage_layout.gd` checks the native Forever rectangles and visible line counts.

The separate `Bonus Objectives` module appears after tracked achievements and before world quests when the snapshot has optional steps. Scenario bonus blocks have no title or POI button. Each criterion displays `current/required description`, with normal or completed text color. The first line alone has a nub for an unfinished step or check for a completed step; later criteria have no icon. The module clears with the scenario snapshot. Both skins use this common presentation and their existing tracker art. Source: local Retail Blizzard_BonusObjectiveTracker.lua `ProcessScenarioBonusObjectives`, Blizzard_ObjectiveTrackerManager.lua, and the module/anim-line XML templates.

Gnomeregan649/map90/difficulty1 has one main stage1176. The four authored bonus steps are independent, not main-stage transitions. Viscous Fallout (step1178, creature7079) covers optional credit while the main stage remains pending.

End Time547/map938/difficulty2 has two authored main stages. Show `Defeat Echoes` on entry and after only one distinct Echo kill. After two distinct Echo kills, replace it with `Defeat Murozond` and that stage's objectives. After the final kill, show `Dungeon Complete!` without criterion rows. Both titles are unnumbered per authored `Scenario.Flags`. Quest35358 records completion on the server; it does not require a claim prompt or show a payout. The same scenario snapshot carries every stage. Transition animation/sound, conditional or superseding bonuses, and widget-driven scenarios are out of scope.

Source: local Retail Blizzard_ObjectiveTracker/Blizzard_ScenarioObjectiveTracker.lua and .xml; GlobalStrings.csv. Data/import contract lives in game-server docs/specs/scenarios.md. Bonus acceptance uses the Forever registry, account dispatch, wire round trip and private UDP entry/death/exit. A registry/model assertion does not establish a live playthrough.

Native acceptance evidence, HP-primed fixture boundary and remaining content/render limits are recorded in the [system page](../wiki/systems/scenarios.md#coverage-boundary). Do not equate that bounded death-credit proof with full-health solo combat or an authored multi-main-stage playthrough.
