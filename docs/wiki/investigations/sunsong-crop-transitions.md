# Sunsong Ranch crop transitions

Retail spell records summon separate soil and cabbage actors. The fast EZ-Gro quest shows a puff at ripening; the shipped farm spell data contains an appearance kit. Survival has more growth states than this reference, and its GameObjects have no authored crop-growth sequence.

## Content

### Which models are on the farm?

**VERIFIED — sources and rows.** In Retail DB2 `12.1.5.70448`, `SpellEffect.Effect=28` (`SPELL_EFFECT_SUMMON` in TrinityCore) puts a creature entry in `EffectMiscValue_0`. `world.db`'s imported TrinityCore `tdb_creature_template_model` rows (index 0, `VerifiedBuild=69497`, `DisplayScale=1`) bind those entries to the creature displays below. `CreatureDisplayInfo` and `CreatureModelData` are the Retail DB2 rows; the listed scale is the display multiplier.

| Retail state | Spell / SpellEffect row → creature entry (EZ-Gro in parentheses) | CreatureDisplayInfo → CreatureModelData → FileDataID | Scale |
|---|---|---|---:|
| Untilled Soil | 110964 / 123215 → 58562 (115327 / 129097 → 59985) | 40194 → 4585 → 605598, `pa_farmsoil_untilled.m2` | 1 |
| Tilled Soil | 110962 / 123212 → 58563 (115331 / 129103 → 59990) | 40195 → 4586 → 605596, `pa_farmsoil_tilled.m2` | 1 |
| Parched Green Cabbage | 110965 / 123216 → 58565 (115329 / 129101 → 59987) | 40196 → 4326 → 529755, `v4w_farmcrops_20.m2` | 1.5 |
| Growing Green Cabbage | 110967 / 123219 → 58566 (115333 / 129105 → 59991) | 40197 → 4326 → 529755 | 1.5 |
| Ripe Green Cabbage | 110970 / 123223 → 58567 (115061 / 128700 → 59833) | 40198 → 4326 → 529755 | 2.5 |
| Bursting Green Cabbage | 123358 / 155587 → 63157 | 40198 → 4326 → 529755 | 2.5 |

**VERIFIED — Survival GO assets, not extra Retail Ranch phases.** `GameObjectDisplayInfo` has soil `12093 → 605598`, soil `25548 → 605596`, generic seedling `11006 → 527531` (`v4w_farmcrops_03.m2`), green cabbage `11271 → 529755` (same mature model as the Ranch), and dry plant `114295 → 4897304`. The local M2 `sequences` arrays of these five files each contain only animation 0, variation 0, length 3333 ms: no GO Spawn 145 or Birth 158. The other crop and wither models currently in `crops.tsv` also have only sequence 0. Spinach uses the generic seedling at Survival-specific stage scales; 114295 is not evidence of a Retail withered cabbage. The row pair 40196/40197 uses the same model and scale, even though the two actors have different names.

### What moves?

- **VERIFIED — historical footage.** allOfWoW `[wje0zXgKMr8]`, recording identified by its author as Retail 7.0.3, quest 30256: two small EZ-Gro cabbages at 00:11.5; a pale green/white puff over the plants around 00:12.0; visibly larger cabbages by 00:12.5. This is the fast intro quest, not an overnight reset sample. The camera and the effect obscure the exact instant of the model handoff: the sample does not establish an authored grow-in scale curve or a crossfade. Exact reference-frame sheet is in the lane's diagnostics.
- **VERIFIED — authored farm appearance kit.** `SpellName 115571` (`Player Farm - Crop Appears Poof`) → `SpellXSpellVisual 51345` → `SpellVisual 23681` → `SpellVisualEvent 53163` (start 3, end 13, caster target 1) → `SpellVisualKit 23768`. Child rows `SpellVisualKitEffect 43001/43002` specify `SoundKit 8473` (entry 8760, FDID 568016) and `SpellVisualKitModelAttach 292392` (root attachment −1, no animation IDs). `SpellVisualEffectName 12362` has scale 1.5 and FDID 608305, `pa_farm_magicdust.m2`. `CreatureDisplayInfo.StateSpellVisualKitID` is 0 in rows 40194–40198. No `SpellEffect.EffectTriggerSpell` row references 115571 in this dump, and the summon spells in the table have no `SpellXSpellVisual` row. This does not rule out a script cast.
- **INFERRED — on-ripen trigger.** The purpose of the named appearance spell and the observed tutorial puff fit kit 23768 on arrival of the ripe crop. The video does not identify a kit or packet; the dispatch of 115571 in Retail and the exact behavior at a regular reset, harvest, or a wither are not verified. Blizzard's 5.1 notes explicitly describe the Runty visual (compare `SpellXSpellVisual 50177` → `23840`, state kit 23971), not a generic growth animation.
- **VERIFIED — implementation choice, not Retail timing.** Survival plays 23768 once on a received growing-to-ripe edge for the same crop, not on the first plot snapshot or each progress update. Authored Spawn/Birth is used if the incoming M2 has it. For the current Stand-only models, a 0.60-second smoothstep controls a two-model crossfade, with a 0.65→1 crop size multiplier; a same-model change blends its scale on the original node. Wither uses the same model blend. Harvest removes the crop pick immediately and fades its model. A planted plot returns to untilled soil; a first harvest of an original ADT crop pairs the crop fade with incoming tilled soil. These are distinct server paths.

## Sources

- Retail `12.1.5.70448` local DB2 (`data/db2/active`), `data/community-listfile.csv`, and local CASC M2s by FDID above. No Wago lookup.
- TrinityCore-derived `world.db` tables `tdb_creature_template` and `tdb_creature_template_model`; TrinityCore `ea5113cce9`, `SharedDefines.h` `SPELL_EFFECT_SUMMON`, and `Creature.cpp` `NoBirthAnim`. The generic birth flag is not an assignment to a Ranch model.
- [Learn and Grow IV: Harvesting, allOfWoW](https://www.youtube.com/watch?v=wje0zXgKMr8&t=11s) — Retail 7.0.3 footage and time sequence only.
- [Blizzard 5.1 Landfall notes](https://worldofwarcraft.blizzard.com/en-us/news/7922040/51-landfall-now-live) — the separate Runty visual; [Blizzard's 5.2 day at Sunsong Ranch](https://worldofwarcraft.blizzard.com/en-us/news/8717943/a-day-on-the-isle-of-thunder) — overnight harvesting context.
- solarityclient `00cde39d14`, `crates/systems/src/object/behavior.rs`, `GameObjectAnimationState::Spawn` → 145.
- game-server `crates/server-survival/data/crops.tsv` and `farming/model.rs::displays` — the Survival GameObject stage mapping.

## See Also

- [[survival-fields]] — client visual and field work behavior.
- [[rebuild-guard]] — steady-frame resource churn limits.
