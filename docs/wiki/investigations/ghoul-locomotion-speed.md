# Ghoul locomotion playback speed

The Survival report on 2026-12-03 described zombies moving too fast. The Ghoul's zero M2 sequence speed explains why its leg animation does not respond to ground speed in our client. Retail's ordinary movement playback also does not divide by a substitute speed in this case. This finding does not establish the cause of the reported world displacement.

## Authored data

VERIFIED — the inline MD20 sequence arrays in `data/models/` contain the following values (yards/second and milliseconds):

| Model FDID | Walk (ID 4) speed / duration | Run (ID 5) speed / duration |
|---|---|---|
| 1574421 Ghoul | 0 / 1000, both variants 0 and 1 | 0 / 666 |
| 1888300 Zombie | 2.5 / 1100 | 6.944444656 / 666 |
| 1598184 Abomination | 2.5 / 1334 | 6.944444656 / 666 |

Ghoul uses indices 3 and 4 for Walk and index 5 for Run. Its `movespeed` float is zero in all three records. VERIFIED — `locomotion_playback_rate` in `godot/core/src/movement_animation_data.rs` returns 1 when the authored speed is zero; the positive-speed case divides ground speed by authored speed. `godot/rust/src/animation/mod.rs` uses this rate to advance the locomotion clock.

## Retail rule

VERIFIED — in `Wow70688.decrypted.exe` (Retail 12.1.5.70688):

- `0x142128d37–0x142128d49` passes default speed type 3 and the movement speed to `0x1420dda20`. Its `0x1420ddb25–0x1420ddb2d` stores the input at segment offsets `+0x48` and `+0x2a`.
- `0x1420e89b4–0x1420e89c6` reads the selected manager rate at `+0x3e0` or `+0x3e4`; both initialize to 1.0 at `0x1420e3571` and `0x1420e357b`.
- `0x1420e89f1–0x1420e8a57` selects type 3, queries sequence information and compares the absolute sequence speed against the float at `0x144377218` (1e-5). A positive value above the threshold permits division at `0x1420e8a59–0x1420e8a5e`. Zero branches to `0x1420e8a81–0x1420e8a9d`: it multiplies the manager factor by the segment's authored speed, not the unit's ground speed. No bounds-derived speed enters this branch.
- The movement kit table at `0x143d949b8` maps ordinary movement type 1 to kit 41. The local `AnimKitSegment.csv` for 12.1.5.70448 has segment 23, parent kit 41, with `Speed=1`.

INFERRED — with the normal manager rate and ordinary movement kit, Ghoul Walk and Run play at their authored rate in Retail, independent of ground speed. The older `wowdecomp15890` implementation explicitly returns the segment record's speed for a near-zero sequence speed in `CAnimKitManager::ComputeSegmentAnimSpeed` (type 3). No source in this investigation supports inventing a nonzero reference speed for Ghoul. The runtime rate is unchanged. A matched live Retail gait capture and the cause of the Survival speed report remain unverified.

## Sources

- Local M2 files above: inline MD20 sequence count/offset at MD20 `+0x1c`, 64-byte records, authored speed float at record `+0x08`.
- `/home/osso/Projects/wow-retail-decompile/Wow70688.decrypted.exe` — disassembly and `.rdata`, addresses above.
- `data/db2/12.1.5.70448/AnimKitSegment.csv` — segment 23.
- `~/Repos/wowdecomp15890/WoW/Source/Object/ObjectClient/AnimKit.cpp:671–694` — older type-3 playback behavior.
- `~/Repos/WebWowViewerCpp/wowViewerLib/src/engine/persistance/header/commonFileStructs.h:234` — sequence movement-speed field.
- [M2 movement playback policy](../../../godot/core/src/movement_animation_data.rs) and [native animation clock](../../../godot/rust/src/animation/mod.rs).

## See Also

- [[animation]] — authored sequence timing and replicated gait selection.
- [[open-source-wow-clients]] — client reference catalog.
