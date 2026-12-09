# Native Mythic Keystone UI

Verified: 2026-11-12. [Client contract](../../specs/mythic-plus.md) owns UI scope; [server runtime/proof](../../../../game-server/docs/wiki/systems/mythic-plus.md) owns authority, persistence, numeric gates and private run outcomes.

## Content

Account decodes ChallengeSnapshot over the headless transport. One shared screen builds the Mainline398x548 Font frame and completion banner; the existing objective tracker hosts ChallengeModeFrame ahead of quests. Skin changes resync the same elements. Font interaction travels through the normal physical game-object right-click path; bag pickup/slot click or drag emits the authenticated Slot request. No native fixture injects a challenge state. The Forever-only level-90 Group Finder page renders the server's MythicPlusPageSnapshot: season dungeons and bests, weekly affixes, the current keystone, and an optional server score.

Two native defects were reproduced during live proof: a rendered Font did not route through use_game_object, and generic button chrome obscured the slotted item icon. The dispatch now calls use_font_of_power; the48x48 clickable slot uses the existing transparent item-slot host with the authentic icon as its child. Both fixes have physical/PNG proof, not source-shape assertions.

`tests/mythic_plus_live.gd` connects only private5800 fb_* accounts, drives viewport input, exports real snapshots and captures1280x720 PNGs. Require an actual adminPing before login, not merely an existing UDP socket; startup SQL can outlast the legitimate5s transport timeout. The populated dungeon can kill a test actor while inspecting UI; private Revive/Damage use is explicitly recorded in the server proof. Neither native screenshot nor that harness certifies natural-party combat or full Azure visual receipts.

## Group Finder page — 2026-11-12

**VERIFIED, CODE:** The Forever level-90 Group Finder page uses the server snapshot and does not calculate score; an absent score produces no score widget.

**VERIFIED, LIVE:** Private UDP `127.0.0.1:5997` capture for throwaway level-90 `PageProof` shows the Forever page, current challenge 586 keystone at +2, two weekly affix icons, one season-best level (+2), and `score: null`. The season-best row came from the test-only admin seed; it is synthetic, not a played run. The 1280×720 screenshot and three 3× crops are under `/syncthing/AgentShared/2026-11-12/mythic-plus-group-finder/`.

**VERIFIED, SOURCE GEOMETRY:** The audited Retail `Blizzard_ChallengesUI.xml/.lua` values match the engine layout: inset `(4,20)` at `555×404`, WeeklyInfo `(6,12)` at `550×392`, affix icons `52×52` with `10` spacing, and the dungeon row's width-based size formula, `2` spacing and `5` bottom offset. No clipping or overlap is visible in the audited areas. **UNVERIFIED, PIXEL DIFF:** No Retail raster capture was available, so this is not a pixel-by-pixel screenshot comparison.

## Active run affixes

The tracker uses the affix IDs in `ChallengeRun` in server order, not the Group Finder's weekly snapshot. The client projects the eight local Midnight Season 2 `KeystoneAffix` rows to icon, name and description. Both skins use the same tracker with the authored `ChallengeMode-AffixRing-Sm` member. The Adventure Guide shows the same active names in its text summary. This presentation does not change affix policy or world effects.

## Sources

- [UI model](../../../godot/ui-model/src/challenge.rs), [Group Finder page model](../../../godot/ui-model/src/mythic_plus_page_component.rs), [native host](../../../godot/rust/src/challenge.rs), [right-click dispatch](../../../godot/rust/src/merchant.rs).
- [Font live fixture](../../../godot/tests/mythic_plus_live.gd), [Group Finder page fixture](../../../godot/tests/mythic_plus_page_live.gd), [client contract](../../specs/mythic-plus.md), [authoritative server/proof](../../../../game-server/docs/wiki/systems/mythic-plus.md).
- Local Retail source: `Blizzard_ChallengesUI.xml` and `Blizzard_ChallengesUI.lua` in the installed `BlizzardInterfaceCode` tree.

## See Also

- [Server boss scripts](../../../../game-server/docs/wiki/systems/boss-scripts.md) — encounter frame/progress producers.
- [[native-hud-edit-mode]] — supported skin/layout ownership.
