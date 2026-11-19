# Floating combat-text parity audit

This compares the native world strings in Retail 12.1.5.70688 and its Lua self-frame with the shared engine paths. The November 19, 2026 audit corrects the older attribution of the world font size, four-slot policy, and fade schedule. Retail supplies behavior; there is no Forever/Modern branch in the combat-text renderer.

## Coverage matrix — November 19, 2026

| Case | Evidence and implementation |
|---|---|
| Self damage and healing | **VERIFIED (Lua):** `CombatText.lua:120–182` formats received damage/heals and groups ordinary values. `CombatTextConstants.lua:26–71` supplies red melee, purple spell and green heal colors. Self damage vs world damage are independent. **INFERRED (wire mapping):** `CombatLogEvent.amount` is the display operand, not `amount - overflow`; the server populates post-mitigation damage or post-absorb heal (before overkill/overheal accounting). |
| Self miss, resist, absorb and block | **VERIFIED (Lua):** `CombatText.lua:120–150,218–254` gates avoidance and reduction separately. Partial reductions use a distinct format and the original type's color; only fallback damage uses `arg4` to select critical animation. Noncritical melee `BLOCK` fallback uses `CombatTextUtil.GetFormattedBlockMessage`. **INFERRED (wire mapping):** zero landed damage plus a single positive mitigation column maps to a full-reduction notification, even when the server calls it `Damage`. Positive healing absorb has its own switch. There is no evidence for choosing a Retail event type when multiple mitigation columns are nonzero. |
| World hit, miss and overkill | **VERIFIED (bytes):** `0x142143ec3` adds a second numeric operand; `0x142143f28` uses style 7 and `COMBAT_TEXT_BLOCK_REDUCED`; `0x142143f2e–0x142143f73` uses styles 5/6 and `COMBAT_TEXT_ABSORB_AMOUNT` only when the first operand is zero and the second nonzero. The separate word path `0x142144170–0x142144398` gates world damage, periodic, and pets, and maps plain absorb to style 5, other avoidance to 9. **INFERRED:** the second numeric operand is shield absorb (the tested wire field); no overflow operand is used in these format calls. |
| World school color and pets | **VERIFIED (bytes):** damage publisher `0x142143dda–0x142143ec3` chooses white player style and optional `0xFFFF8400` / `0xFFFFDE00` owned color, not a per-school palette. **INFERRED:** classify the engine's swing/spell origin from `spell_id`; the game does not carry Retail's spell appearance flags here. Owned guardians reuse pet presentation; no distinct guardian color or arbitrary ownership depth is established. |
| Self crit, fade and arc | **VERIFIED (Lua):** `CombatText.lua:311–326,395–403`, `CombatTextConstants.lua:3–10` and `CombatTextUtil.lua:3–16` specify integer 30→60→30 heights and a 1.9 s lifetime, with fade from 1.3 s and a 150 px fountain radius. Crits use stationary StandardScroll even in fountain mode. |
| World crit and distance | **VERIFIED (bytes):** `WORLDTEXTSTRING` uses style heights and curve (`0x141e68080–0x141e68214`, table `0x144868b78`, pop `0x144191030`). Multipliers before the floor are `2−clamp((depth−2)/8)`, `1`, and `1−0.4×clamp((depth−15)/15)` in the <10, 10–15, and >15 yard paths (`0x141e67ac1–0x141e67c64`). The +0x1c style field is read as a motion coefficient, not a font multiplier in the traced height evaluator. `WorldTextScreenY_v2` and `WorldTextCritScreenY_v2` are written to the position offset, not the font height (`0x141e64fdf/0x141e64ffa`, ctor writes +0x38). **INFERRED:** translate the normalized value to a Godot em via the `.6` divisor passed to font measurement in `0x141e68299` and use Godot perspective projection for position. No Retail raster was compared. |
| World fade and travel | **VERIFIED (bytes, non-directional):** `+0x44` multiplies all three table timings and is `.75` on the non-directional constructor arm (`0x141e688db`); the update reads `+0`, `+4`, `+8` at `0x141e67969,0x141e67bcb,0x141e67c85`. Travel is `t×(vector−gravity×lifetime×t)` on the vertical axis (`0x141e67d8d`, `0x141e67eb2`). Initial planar randomness is ±0.25 times its CVar (`0x141e64efd–0x141e64fc5`); the non-directional moving branch uses random Z travel and zero lateral travel at defaults. **INFERRED:** attach to the authored model-top/nameplate position in engine coordinates. The Retail holder/override direction and viewport-edge clamp are not implemented. |
| Priority and performance | **VERIFIED (bytes):** `0x141e64a8d–0x141e64bef` searches four indexed slots, replaces style 8 when appropriate and scans slots 3 through 0 for a strictly smaller compare amount if full. An avoidance word has no compare argument. There is no tick sum on the add or flush path (`WORLDTEXT-1215-FOLLOWUP.md` §9). **INFERRED:** use the same policy for the available non-directional engine events. The large-text branch and upstream coalescing are not used as evidence for full parity. |

### Why the old sizing formula was wrong

`0x141e637c0` dereferences `this+0x10` as a sprite pointer and reads `WorldTextMinSize` and `WorldTextMinAlpha_v2` on that sprite path. World damage strings store their **integer style index** at `+0x10`. The name sprite's `0.2 * viewport / distance` path is not the damage string's height evaluator. The engine no longer substitutes a 10-yard calibration for that path. The 0.015/0.0275 CVar pair is a placement offset, not a 1.833× crit size ratio. The older model-origin lift and vertical ladder are removed; same-unit collisions remain a visual proof gap until the directional and screen-placement branches are fully traced. `CombatFeedback.lua` is unit-frame feedback, not a source for the native world text's glancing-hit size.

### Evidence limits

`0x142252c10` has grouped and ungrouped integer format branches, controlled by a runtime global. The exact world grouping default and any separate suffix behavior are not inferred from the function name. Outgoing heal absorb, directional vector admission, native edge/overlap parity, and the CVar for every auto swing remain open. Logs can prove outcome and ownership, not Retail pixel position or style.

## Engine live check — November 19, 2026

**VERIFIED (Forever):** Private-server combat-log events matched 3× crops for received melee and Frostbolt, healing, full and partial absorb, Miss, player damage from physical and Arcane spells, and the pet's orange swing and yellow Bite. `Absorb` also appeared when Frostbolt arrived as `Damage` with `amount=0` and `absorbed=510`. A final Steady Shot displayed `486` with `amount=486`, `overflow=265`, and `crit=true` in the event. The projected em sampled 37.1 → 55.2 → 29.9 px at a fixed label center. A Flash Heal label traveled along the self fountain and faded; a regular Arcane Shot label traveled and faded on the shorter world clock.

The motion samples are label geometry and alpha, not pixel-derived glyph metrics. The capture uses Forever only; it does not verify Modern rendering or Retail raster parity. Rust tests cover the world Resist word and partial self-resist formatting. No live Resist event was captured: the stun-resistance aura applied, but the sampled Snap Kicks did not produce Resist. See `/syncthing/AgentShared/2026-11-19/combat-text-parity/README.md` and its paired events and frame samples.

## Sources

- [Gethe Retail UI mirror](https://github.com/Gethe/wow-ui-source/tree/live/Interface/AddOns/Blizzard_CombatText) — `Shared/CombatText.lua`, `CombatTextUtil.lua`, `CombatTextConstants.lua`, and Mainline overrides; audited using the local Retail cache.
- Retail image `/home/osso/Projects/wow-retail-decompile/Wow70688.decrypted.exe`; `work/WORLDTEXT-1215-{ANSWER,FOLLOWUP,ANSWERS}.md` for secondary transcriptions. When the summaries disagree, use the instruction traces above.
- CVar defaults in `/home/osso/Projects/wow/wow-ui-sim/src/cvars.yaml`; GlobalStrings IDs 10814, 15644, 15645, 41089 and 49270 in the local 12.1.5.70448 export.
- Server `crates/server-combat/src/spell_cast/effects.rs` publishes post-mitigation damage and post-absorb heals, with a separate `overflow`.
- Older anchor and shadow corroboration: `/home/osso/Repos/wowdecomp15890/{PlayerName,WorldText}.cpp`. Not proof of the current raster.

## See Also

- [[spellbook-action-bar]] — cast pipeline and combat-log producer.
- [Floating combat text contract](../../specs/floating-combat-text.md) — behavior and tests.
