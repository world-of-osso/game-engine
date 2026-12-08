# Modern crafting source gaps

Verified: 2026-10-16. Allowed inputs: local Retail 12.1.5.70391 CSV/CASC, read-only world.db/TDB1210, pinned TrinityCore a352b1fa, pinned WoWDBDefs d6f50d4f351193e84226aa62a36faa0f58528afa, installed Mainline UI. Receipt JSON files record raw URLs and SHA-256.

## CRAFTING_OPERATION_COMPOSITION

TrinityCore `src/server/game/Spells/SpellEffects.cpp` lines380/389 maps `SPELL_EFFECT_CRAFT_ITEM`288 and `SPELL_EFFECT_RECRAFT_ITEM`297 to `Spell::EffectNULL`. SHA-256: `fb804a9dfa59a1bb3ccaea7aeaec5850f2eeb6f5f177681dbe5da9377aa05b74`. The pinned raw URL is recorded in `trinitycore.json`.

Installed `Blizzard_ProfessionsTemplates/Blizzard_ProfessionsRecipeSchematicForm.lua` lines282–286 calls `C_TradeSkillUI.GetCraftingOperationInfoForOrder` or `C_TradeSkillUI.GetCraftingOperationInfo`; it does not implement their calculations. Lines290–299 consume their result. CraftingData/quality/difficulty/reagent/effect/curve tables identify authored inputs, but do not define operation composition. No default quality, skill contribution, random roll, concentration cost or recraft lineage rule can be inferred from those identities alone.

Lead clarification explicitly confirms no permitted operation oracle. Authoritative outcome evaluation must return this gap; crafted quality remains unassigned. Reagent selection validation is not craft success and must never consume items or advance skill while this gap remains.

## CRAFTING_REAGENT_SKILL_COMPOSITION (part of CRAFTING_OPERATION_COMPOSITION)

Rechecked 2026-12-08 against the pinned Retail 12.1.5.70391 CSVs. `GlobalStrings`49413 (`PROFESSIONS_CRAFTING_HELP_BASIC_REAGENTS`) and49999 (`PROFESSIONS_TUTORIAL_REAGENT_QUALITY`) confirm that higher-quality reagents improve crafting skill. They do not specify its magnitude, the weight of each slot or the treatment of mixed tiers. Cached Mainline `Blizzard_Professions.lua:90–104` delegates even the reagent difficulty and bonus tooltip text to `C_TradeSkillUI.GetReagentDifficultyText` and `GetCraftingReagentBonusText`. `Blizzard_ProfessionsRecipeCrafterDetails.lua:380–392` displays returned `baseDifficulty`, `bonusDifficulty`, `baseSkill`, `bonusSkill` and `concentrationCost`. These are outputs of the native operation API, not formulas. `TradeSkillUITypesDocumentation.lua:170–191` declares these fields and the quality and skill thresholds; `TradeSkillUIDocumentation.lua:173–205` declares the allocated reagent list and concentration toggle as operation inputs.

Concrete Leatherworking recipe375188:

| Source | Verified rows and columns |
|---|---|
| `SpellEffect`1001428 | `Effect=288`, `SpellID=375188`, `EffectMiscValue_0=296` |
| `CraftingData`296 | `CraftedItemID=193487`, `ItemBonusTreeID=3728`, `CraftingDifficultyID=2`, `CraftingDifficulty=80`, `CraftSkillBonusPercent=0` |
| `CraftingDifficulty`2 | `CraftSkillBonusPercent=25`; this is the authored maximum percentage used by the existing threshold catalog, not the contribution of any allocation |
| `CraftingDifficultyQuality`4–8, joined to `CraftingQuality`4–8 by `CraftingQualityID` | `Order=0..4`, `QualityPercentage=0,20,50,80,100`, `QualityTier=1..5`. The existing threshold evaluator computes difficulty × percentage / 100: thresholds0,16,40,64,80 for an already-composed skill value. |

`ModifiedCraftingSpellSlot`4636/4637 requires2/10 units in slot149/146; `MCRSlotXMCRCategory`1020/1017 joins these to category159/156. For category159, `CraftingReagentQuality`290–292 lists items193222–193224 respectively; for category156, rows281–283 list193208,193210,193211. All six rows have `MaxDifficultyAdjustment=0` and `ReagentEffectPct=0`. `Item.CraftingQualityID` joins these to `CraftingQuality`1,2,3 with tiers1,2,3. Thus the tier differs while both reagent modifier fields remain identical. Nothing in this join supplies the missing item-tier-to-skill weight or aggregation/rounding rule. The 25% maximum alone cannot determine the contribution of two tier3 units mixed with ten tier1 units. The server's existing recipe375188 threshold test (supplied skill39 versus40) is not a test of reagent-derived skill.

### CRAFTING_OUTPUT_QUALITY_APPLICATION

For `CraftingData`296, the pinned `CraftingDataItemQuality` export has no rows; the authored base item and bonus tree do not establish which quality-specific instance modifiers a successful craft must apply. Do not treat the base item as a known quality output. The variant join is independently verifiable for spell367712 (`SpellEffect`911605 → `CraftingData`7): `CraftingDataItemQuality`16,17,18 lists items190531,190530,190532 respectively. `Item.CraftingQualityID` gives2,1,3, not the variant row order. That join supplies output identities but neither the selected tier nor the operation that produces it.

## CRAFTING_CONCENTRATION_COST (part of CRAFTING_OPERATION_COMPOSITION)

`CraftingDifficulty`2 has `ConcentrationSkillCurveID=77358` and `ConcentrationDifficultyCurveID=77359` (both `Curve.Type=0`, `Flags=0`). Verified `CurvePoint`217718/217720/217722 on curve77358 have `Pos_0=20,50,80` and `Pos_1=1.75,2.5,3.25`; curve77359 points217728/217729 have `Pos_0=0,1000` and `Pos_1=150,150`. These provide curve coordinates, not the domain transformation from effective skill/difficulty, the combination of the two curve results, rounding or the spend rule. Mainline's operation API returns `concentrationCost`; `Blizzard_ProfessionsRecipeSchematicForm.lua:290–299` retries without concentration if the native call fails, not by computing a cost. Neither a currency ID nor these curves establishes a payable cost. The independent wallet-origin gap below also remains open.

For reproducibility, additional inspected CSV SHA-256 values (under `data/db2/12.1.5.70391/`; other inputs are in `local-db2.json`):

- `CraftingDifficulty.csv`: `dadb98a4dc9bef754bd9b64374a87bb12932b181dc52d10abf424f70f12bd747`
- `CraftingQuality.csv`: `3598121c06475d3f6aeafc520f1d213114a3c4893f2a391f82e78d9382348fee`
- `CraftingDataItemQuality.csv`: `2b8e0e6378deb2a3e388504b431b54138ebbc65fd5ed786eb65b57d609144a3f`
- `Item.csv`: `ad7443dfa7a783d3a64f5df7f86dc226bf08ccbe813158614356fde0972f5464`
- `Curve.csv`: `2b0f3d6df69515ae3802373a0cb4cbc6740857a4590f38c9f3ee2301d3ee9f08`
- `CurvePoint.csv`: `1bb018d9a6d8615c1df228d6b30451b8f8902c5b838147c28c6c8fb17ed60f57`

## Existing sourced behavior

Specializations already reuse the server trait engine and authoritative currency spending. Public/guild/personal fixed-output orders already have server escrow, visibility/eligibility and mail delivery. Recraft UI already exposes an owned-item element with disabled submission. Existing proof is catalogued in `docs/wiki/systems/crafting-ui.md`; it is not evidence for quality/concentration/recraft outcomes or knowledge acquisition.

## CRAFTING_CONCENTRATION_ORIGIN

`ProfessionExpansion` maps Dragon Isles Leatherworking SkillLine2830 to CurrencyTypes3049. Its authored fields are MaxQty1000, RechargingAmountPerCycle1 and RechargingCycleDurationMS345600; these describe capacity and cycle units, not an initial wallet grant or a recharge epoch. No permitted source establishes when a character first receives this currency or its recharge origin. Missing wallet entries must remain unknown, not zero/full; no epoch, login-time origin, automatic grant or offline refill is assigned.

Installed `ProfessionsCurrencyTemplate` is110×32, icon24×24 LEFT, label LEFT of icon RIGHT+6,y+2; CraftingPage anchors it TOPLEFT120,-35. Lua728–824 reads native currency info, refreshes per cycle duration/1000 and displays quantity/max. The native API does not expose its implementation here. Metadata/display support is not evidence for a live recharge authority, concentration cost, or crafting outcome. Source hashes are in local-db2.json and local-ui.json.
