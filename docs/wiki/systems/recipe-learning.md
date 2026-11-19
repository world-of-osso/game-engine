# Recipe learning feedback

Before this change, Survival books and skill thresholds refreshed `SurvivalRecipeList` and profession learning refreshed `ProfessionSnapshot`/`SpellsLearned`. Those state updates did not acknowledge a newly learned recipe. The server now sends the owner `RecipeLearned` separately; initial state and relog do not replay the event.

`godot/network` receives the ordered event, `Account` forwards it, and `GameClient` sends the same display record to System chat and the recipe alert queue. Standard recipes use their spell name and skill-line icon. Survival uses the recipe catalog name and the existing Survival Crafting portrait (FDID 134520); Survival does not invent a Retail `SkillLine` or rank. `ERR_LEARN_RECIPE_S` (GlobalStrings 12167) is the recipe branch; `ERR_LEARN_SPELL_S` (11931) is the spell branch, not used here. The receipt uses the recipe name, not the title of the consumed book or the profession opener.

## Retail and Forever sources

- VERIFIED: Retail FrameXML 12.1.5.70783 (`90803b8` local UI import), `AlertFrames.lua:690` and `AlertFrameSystems.lua:972–1025` use two visible alerts and six queued, a masked skill icon, title `NEW_RECIPE_LEARNED_TITLE` (GlobalStrings 32297), title `UPGRADED_RECIPE_LEARNED_TITLE` (32307) for rank > 1, and SoundKit **73919**. Rank stars use the authored 12/24/36 × 12 crops; recipe-level suffixes are not supplied by the current acquisition paths.
- VERIFIED: `AlertFrameSystems.xml:2218–2305` gives the 312 × 89 background, 64 × 64 icon at x18, white title centred at x187/y15, gold recipe name in the 182 × 38 name box, glow and shine. `AlertFrames.xml` and `AlertFrames.lua:826–885` supply the bottom-128 anchor, 4-second hold, 1.5-second fade and 1-second hold after pointer leave. The `recipetoast-bg` member (5518, atlas 742) maps to FDID 1337565 and x1–313/y1–90 in both local Retail and Forever exports. Font objects use the authored 12 px Friz Quadrata face.
- VERIFIED: active Retail 12.1.5.70448 SoundKitEntry 176774 maps 73919 to FDID 1133997 at gain 0.316227764. The `Learning` spell 483 cast event (`SpellXSpellVisual` 178 → visual 222, `SpellVisualEvent` 7449 → kit 368, `SpellVisualKitEffect` 961) and the trainer impact kit 362 both reference SoundKit **1455**, FDID 568274, gain 0.707945764. The common owner learn cue uses 1455; the toast cue plays only when its alert appears. The local CASC copies match both installed `data/sounds` Oggs byte for byte.
- INFERRED: The authored `SkillLineAbility.SupercedesSpell` chain corresponds to `C_Spell.GetSpellSkillLineAbilityRank` for existing ranked profession recipes. It is not a profession skill rank.

The player bundle includes the atlas through DB2 and explicitly includes the XML/Lua direct files 235399, 1342533, 1342537 and 1342538. The two Oggs use the existing raw sound cache. No canonical assets are changed by this feature.

## Live proof

- VERIFIED (private Linux run, November 19, 2026): the Forever client connected to `127.0.0.1:5985` with a fresh redb and a newly created Survival character. Using the actual bag slot for item 728 consumed one copy and showed “New Recipe Learned!”, “Westfall Stew” and the Retail System chat line. The native playback history recorded 1455 followed by 73919. This proves Ogg load and playback start, not physical audio output: the private Godot instance used its Dummy audio driver. The 1280 × 720 frame and two pixel-preserving 3× crops are under `/syncthing/AgentShared/2026-11-19/recipe-learned/`.

## See also

- [Professions Frame](../../specs/professions-frame.md#data)
- [Survival scavenging](../../specs/survival-scavenging-client.md)
- [Native sound](sound.md)
