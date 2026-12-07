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

Native edge/overlap parity, the CVar for every auto swing, and the event-to-vector mapping for directional numbers remain open. Logs can prove outcome and ownership, not Retail pixel position or style.

## Integer format and directional inputs — December 7, 2026

- **VERIFIED (bytes and en-US data):** `breakUpLargeNumbers` registers with default `1` (`0x14017ede7–0x14017ee64`; also local `cvars.yaml:94`). Native damage at `0x142143ee6`, including the amount later wrapped by Block or Absorb, and healing at `0x1421440df` go through `0x142252c10`. Its integer paths use `LARGE_NUMBER_SEPERATOR` (GlobalStrings ID 22544, `,`) or plain decimal, not suffix abbreviation. The Lua `BreakUpLargeNumbers` call reaches `0x1428558a0` from `0x1412779ef`; that wrapper uses the two numeric formatters which read the same CVar. The engine keeps raw values where `Blizzard_CombatText` does not call that API.
- **VERIFIED (bytes):** World healing passes that buffer directly to `WorldText_Add` at `0x142144165` with style 13 or 14 (both `0xFF00FF00` in the style table). It does not prefix `+`. The Lua self frame does prefix `+` at `CombatText.lua:160–182`.
- **VERIFIED (bytes and en-US data):** `floatingCombatTextCombatHealingAbsorbTarget_v2` means a shield added to the target. The handler checks the CVar at `0x141f72a82` and formats `COMBAT_TEXT_ABSORB_ADDED` at `0x141f72b96` (GlobalStrings ID 24154, `+%s (Absorb)`). The engine's heal `absorbed` field is not this shield-added amount.
- **VERIFIED (bytes):** The directional scale and offset both register a default of `1`. `WorldText_Add` only takes the directional-scale branch with the auxiliary argument and a nonzero field at `+0x98` (`0x141e64aed–0x141e64b25`); `+0x9d` selects the separate override branch (`0x141e64a72`). The directional arm reads a vector at `+0x40…+0x48` and an origin at `+0x70…+0x78` (`0x141e64d08–0x141e64d8d`). The engine combat event has no such vector or origin. Do not substitute a source-to-target position delta.

## Engine live check — November 19, 2026

**VERIFIED (Forever):** Private-server combat-log events matched 3× crops for received melee and Frostbolt, healing, full and partial absorb, Miss, player damage from physical and Arcane spells, and the pet's orange swing and yellow Bite. `Absorb` also appeared when Frostbolt arrived as `Damage` with `amount=0` and `absorbed=510`. A final Steady Shot displayed `486` with `amount=486`, `overflow=265`, and `crit=true` in the event. The projected em sampled 37.1 → 55.2 → 29.9 px at a fixed label center. A Flash Heal label traveled along the self fountain and faded; a regular Arcane Shot label traveled and faded on the shorter world clock.

The motion samples are label geometry and alpha, not pixel-derived glyph metrics. The capture uses Forever only; it does not verify Modern rendering or Retail raster parity. Rust tests cover the world Resist word and partial self-resist formatting. No live Resist event was captured: the stun-resistance aura applied, but the sampled Snap Kicks did not produce Resist. See `/syncthing/AgentShared/2026-11-19/combat-text-parity/README.md` and its paired events and frame samples.

## Forever integer-format check — December 7, 2026

**VERIFIED (engine `34c916e50`):** Two private Forever runs used server-delivered combat events. The same 1,234-point world hit and 12,345-point self hit rendered `1,234` / `-12,345` with default options and `1234` / `-12345` with `breakUpLargeNumbers` off. A normal Flash Heal cast rendered `+11,807` and `+11894`, respectively; the individual cast amounts differ. The damage events used the private server's direct-damage command, not a client preview. All six 3× captures were inspected. Both clients had at least 18 GiB available at launch and a 12 GiB cgroup limit, with swap disabled.

**VERIFIED (rendered fixture, not live combat):** The Forever `combat-scene` case displayed `1,234`, `2,345`, `Dodge`, green `700` without a plus sign, and red `-12,345`. The 3× crop shows the commas and the two white numbers' black shadow without overlap. This does not prove Retail raster parity. The targeted tests passed 23 Godot and 2 core cases.

Captures: `/syncthing/AgentShared/2026-12-07/fct/`. Event, screenshot hash, and resource receipt: `/home/osso/.worktrees/logs/fct-parity-run/receipt.json` on the agent host.

## Sources

- [Gethe Retail UI mirror](https://github.com/Gethe/wow-ui-source/tree/live/Interface/AddOns/Blizzard_CombatText) — `Shared/CombatText.lua`, `CombatTextUtil.lua`, `CombatTextConstants.lua`, and Mainline overrides; audited using the local Retail cache.
- Retail image `/home/osso/Projects/wow-retail-decompile/Wow70688.decrypted.exe`; `work/WORLDTEXT-1215-{ANSWER,FOLLOWUP,ANSWERS}.md` for secondary transcriptions. When the summaries disagree, use the instruction traces above.
- CVar defaults in `/home/osso/Projects/wow/wow-ui-sim/src/cvars.yaml`; GlobalStrings IDs 10814, 15644, 15645, 41089 and 49270 in the local 12.1.5.70448 export.
- Server `crates/server-combat/src/spell_cast/effects.rs` publishes post-mitigation damage and post-absorb heals, with a separate `overflow`.
- Older anchor and shadow corroboration: `/home/osso/Repos/wowdecomp15890/{PlayerName,WorldText}.cpp`. Not proof of the current raster.

## See Also

- [[spellbook-action-bar]] — cast pipeline and combat-log producer.
- [Floating combat text contract](../../specs/floating-combat-text.md) — behavior and tests.
