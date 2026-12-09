# Mythic Keystone UI

The existing keystone/run UI shares Retail Mainline behavior across skins. The Group Finder Challenges page is Forever-only at level 90. Server contract/source qualification: [server Mythic+](../../../game-server/docs/specs/mythic-plus.md).

- Forever-only Group Finder shows Retail PVEFrame tab 3 at level 90. Selecting it opens ChallengesFrame and requests the server's active-season page snapshot.
- ChallengesFrame shows the server's current-season dungeon pool and best-run levels, current weekly affixes, the character's current keystone, and the overall score only when the server supplies one. No client score formula or placeholder rating is allowed; an absent score leaves the score display blank, while a supplied zero displays `0`.
- Dungeon icons without a current-season best are desaturated. Their tooltips show the best level, elapsed time and overtime status when a best exists.
- Bags carry the authoritative keystone item GUID; picking it up and clicking the Font slot sends a bag-ownership-validated Slot request.
- `ChallengesKeystoneFrame` uses Mainline398x548 geometry,48x48 slot, dungeon/level/time labels and120x24 Activate button. Activation closes the slot frame after the server starts the run.
- The shared scenario/objective tracker shows countdown, authored remaining time, weighted forces, encounter kills, deaths and time lost. During countdown and play, it shows the active Midnight Season 2 affix icons in server order, with each affix's authored name and description on hover. Completed/abandoned state displays resulting key level; absent rating stays absent.
- `ChallengeModeCompleteBanner` displays dungeon/level, within/over time and key result from the server; no synthetic completion.
- Every operation uses the existing reliable InstanceChannel. Wrong copy, wrong dungeon, range, death, stolen/moved keys and repeated start are server decisions.

Sources: local Retail `Blizzard_GroupFinder/Mainline/PVEFrame.xml/.lua`, `Blizzard_ChallengesUI/Mainline/Blizzard_ChallengesUI.xml:218-459,578+` and Lua640-746,850-925; `Blizzard_ObjectiveTracker/Blizzard_ScenarioObjectiveTracker.lua:776-846` and `.xml:175-191`; affix icon, name and description: `data/db2/12.1.5.70448/KeystoneAffix.csv:10-11,37-38,41,43-45`. Page data uses the shared Mythic+ protocol and server's active-season catalog/history. Server DB2/source references remain their SSOT.

Proof: targeted UI model `mythic_challenge` and native Font rendering RED/GREEN; inspected private5800 physical Font/bag/slot/Activate in Modern and Forever. Modern within-time upgrade and Forever clock-advanced overtime depletion use production NPC death/BossAI boundaries. [Outcomes/boundaries](../../../game-server/docs/wiki/systems/mythic-plus.md#proof--2026-10-11). The Forever Group Finder page capture and Retail geometry comparison are recorded in the [wiki proof](../wiki/systems/mythic-plus.md#group-finder-page--2026-11-12); its seeded best is synthetic, not gameplay evidence. Unsourced countdown/death/season/rating policy stays server-gated disabled/0; UI does not assign it.

Gaps: authored Azure combat mechanics beyond existing BossAI lifecycle; source-scenario event producers; keystone minimum-level floor/next-dungeon policy; world affix effects and remaining server mechanics, slot drag-removal and completion-banner animation/right-click dismissal. These are not claimed by timer/forces/slot proof.
