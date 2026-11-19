# ScenarioObjectiveTracker

Retail Mainline owns behavior and elements for both Modern/Forever. Forever supplies art only.

Server copy-scoped ScenarioProgress replaces the current scenario and clears it outside supported scenario copies. Current stage, title, criteria counters and completion are authoritative. Character achievement history never initializes a scenario run. NewWorld/disconnect clears client state; late snapshots from another map/copy are rejected.

The tracker appears before quests, replacing the generic dungeon objective list when a scenario snapshot exists. Header uses Scenario.Name except Type3 (dungeon display), which uses `Dungeon`. Stage block uses Retail evergreen scenario header art, current numbered stage or `Final Stage`, stage name and criterion check/nub rows. Objective captions use the Retail offset shadow without a shadow outline. Scenario.Flags bit0x2 suppresses numbered stage text and displays the stage title alone. CurrentStage>NumStages shows `Dungeon Complete!` for Type3, otherwise `Completed!`, and hides criteria.

For a numbered stage, center the label vertically in its Retail 18-unit row. Start the row 18 units below the banner top when the stage name fits on one line, or 10 units below when it wraps. Top-align the name in its 172×28-unit rect, four units below the label. Both rows stay within the banner. `godot/tests/scenario_stage_layout.gd` checks the native Forever rectangles and visible line counts.

Chosen local scenario: Gnomeregan649/map90/difficulty1, authored one main stage1176. No fabricated stage splitting. Imported four bonus steps are not main-stage transitions; separate bonus-objective tracker, scenario reward quests, transition animation/sound and widget-driven scenarios remain unimplemented. Source: local Retail Blizzard_ObjectiveTracker/Blizzard_ScenarioObjectiveTracker.lua and .xml; GlobalStrings.csv. Data/import contract lives in game-server docs/specs/scenarios.md.

Acceptance: targeted both-skin registry test, owner account message dispatch and actual private UDP5810 entry/kill/completion with inspected PNGs. Registry/model evidence is not a live playthrough.

Native acceptance evidence, HP-primed fixture boundary and remaining content/render limits are recorded in the [system page](../wiki/systems/scenarios.md#coverage-boundary). Do not equate that bounded death-credit proof with full-health solo combat or an authored multi-main-stage playthrough.
