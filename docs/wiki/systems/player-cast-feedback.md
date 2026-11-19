# Player cast feedback

Player-only animation sampling shares the cast reducer with target/nameplate bars without changing their presentation. Both skins use Retail timing; Forever changes FlareUI dimensions and fill colours, not cast mechanics.

## Source contract

Cached source root: `~/.cache/wow-ui-sim/blizzard-ui/retail/AddOns/Blizzard_UIPanels_Game/`.

| Feedback | Source |
|---|---|
| Success fills, hides spark, shows full-type flash, plays fade and finish | `Shared/CastingBarFrame.lua:575-600` (`FinishSpell`); type art/finish selection at `45-76` |
| Failed/Interrupted text and interrupted art | `Shared/CastingBarFrame.lua:540-572`; spark callback fills and hides at `669-678` |
| Channel finish retains ending value rather than filling | `Shared/CastingBarFrame.lua:466-479,575-600` |
| Flash alpha 0→1 in 0.2s; standard translated glow/flakes | `Mainline/CastingBarFrame.xml:128-146` |
| Channel translated wisp mask/sparkles, rotation, glow scale and alpha | `Mainline/CastingBarFrame.xml:147-167` |
| Interrupt glow fades for 1s; shake jumps at 0.15/0.20/0.25/0.30s; red spark remains 0.1s | `Mainline/CastingBarFrame.xml:169-187` |
| Normal fade: 0.2s delay then 0.3s; interruption hold: 1s then 0.3s | `Shared/CastingBarFrameTemplates.xml:5-16` |
| Pip at fill edge, type-specific trailing FX and clipping masks | `Shared/CastingBarFrame.lua:188-200,680-719`; `Mainline/CastingBarFrame.xml:326-388` |

This cached Retail source has no `holdTime` member: its hold is `HoldFadeOutAnim`. The classic-style immediate interruption fill (`Shared/CastingBarFrame.lua:564-571`) is not a Forever skin requirement. FlareUI standalone cast bars override dimensions/colours (`data/reference/flareui/Core.lua:281`, `Modules/UnitFrames.lua:75-79,651-661,2225-2234`); their event updater hides a missing cast instead of defining an alternate feedback animation (`630-636`). The requested Retail feedback therefore uses the same clock under both skins.

For the standalone **player** bar, FlareUI `Modules/UnitFrames.lua:78–79,646,653–661` uses remaining time and lighter sky blue for channels (`PLAYER_CAST_CHANNEL`, RGB 0.50/0.75/0.88) and elapsed time and steel blue for casts (`PLAYER_CAST_COLOR`, RGB 0.36/0.56/0.78). The native component uses these flat fills in `FOREVER_STYLE`; Modern's `cast_fill` selects Retail's `ui-castingbar-filling-channel` atlas for a channel in progress. The November 19 live Survival food and sip both rendered the Forever channel fill at RGB 127/191/224, within 1 LSB of the authored colour.

## Implementation

- `godot/rust/src/nameplate_casts.rs`: exposes player-only `CastFeedback` from the existing fade clock; interrupt fills after the red spark.
- `godot/ui-model/src/ui/screens/casting_bar_frame_component.rs` and `casting_bar_feedback.rs`: cropped atlas fill, flash, translated/scaled/rotated FX, spark and shake; Forever retains its 292×26 track, icon and fills.
- `godot/rust/src/ui/castbar_fx.rs`: native shader samples atlas mask regions in track coordinates, preserving ADD/BLEND.
- `godot/rust/src/ui/castbar_preview.rs`: secondary exported API; fixed production reducer snapshots without a session or socket.
- `godot/tests/capture_ui_screen.gd`: existing native capture route, selected by `GODOT_CAPTURE_SCREEN=castbaranim_preview` and `GODOT_CASTBAR_SKIN`, `GODOT_CASTBAR_PHASE`, `GODOT_CASTBAR_TIME` (event at 100.0).

Previously the player had progress/colours and reducer fades, but no completion flash, finish FX, interrupted full state/glow/shake or Retail pip (Forever had no spark; Modern had a solid rectangle).

Native interrupted capture reproduced a lost vertical shake: changing `margin_top` cannot move a bottom-anchored bar. Sampling the XML translation into `translate_x`/`translate_y` moves both axes independently of HUD anchors. The existing capture fixture asserts the actual track origin at timestamp 100.175 and isolates interrupt glow pixels.

A second timestamp regression reproduced channel failure retaining “Arcane Missiles” when no interrupter name accompanied `SpellFailure`. Retail forces interrupted channel stops through `HandleInterruptOrSpellFailed(true, ...)` (`Shared/CastingBarFrame.lua:450-456`); the reducer now honours the failure before or after replicated removal, without requiring a name.

## Survival consumption channels — 2026-11-19

The existing Boil Waterskin field-action message family also carries `Consume { item }` and the server's start, complete and interrupt events. `survival_fields` constructs a channel cast instead of a normal cast; the HUD takes the item name and icon from the item catalog, not from the Retail Food/Drink spell used on the character. Escape uses the field-work cancel request. [Survival needs HUD](../../specs/survival-needs-hud.md) follows the usual `SurvivalStatus` snapshots, separate from the display clock in the cast bar.

The first live run showed the same structure icon for jerky and a waterskin. Both field work and building used the synthetic base `0x5357_0000`; the build-icon lookup misclassified the field action as a structure. Field actions now use `0x5359_0000`, separate from builds and repairs. This also preserves the waterskin icon for Boil Waterskin.

## Art and evidence

Retail atlas files: FDIDs `4505182`, `4505194`, `4549775`, `4550035`, `4550359`, `4550462`. Extract only from local CASC into canonical `data/textures/`; assigned slots may link those immutable files. No synchronous extraction in the per-frame HUD path.

Timestamp tests are `player_castbaranim_*` in `godot/rust/src/nameplate_casts_tests.rs`. CPU model tests alone do not prove native shader pixels.

## Verification — 2026-10-06

Production revision `37b82fb2`; capture fixture `195e31f7`. Locked, detached local helper: 20 `nameplate_casts` tests plus six `target_cast_bar` tests pass; native extension build passes without compiler warnings. Scoped formatting checks pass for changed Rust files. Source is unchanged by the subsequent evidence-only commit.

The existing `capture_ui_screen.gd` rendered ten snapshots on owned headless Weston/Dozen: mid-cast at 100.000, completion/channel flash at 100.100, interruption/failure at 100.175, under Modern and Forever. All native assertions pass. Mid-cast spark centres equal fill endpoints; completed channels retain zero fill; interrupt/failure fills reach full width. Interrupt shake moves both axes by (-1,-1); sampled unglowed fills are Modern atlas red `(0.7647,0.1020,0.1765)` and Forever `(1,0,0)`. Completion isolation changes 3847/3575 pixels (Modern/Forever); interrupt glow isolation changes 6558/6625. All six requested key frames and supplemental Failed/channel images were visually inspected: expected art, flash, full red result text, retained FlareUI geometry/blue fill and correctly placed spark. Bounded feedback visual PASS, not full Retail pixel parity.

Persistent evidence: canonical `data/diagnostics/castbaranim-2026-10-06/`. `modern-{midcast,finish,interrupted}.png` and `forever-{midcast,finish,interrupted}.png` are the requested six; `*-failed.png`, `*-channel.png` and `*-without-feedback.png` are supplemental/isolated controls. `capture-ledger.json` records actual child PIDs, timestamps, revision and extension hash; logs and proof ledger preserve failures and final results.

Every capture exits 0, but shutdown emits texture/font RID allocation errors, ObjectDB leak warnings and host Wayland/Dozen warnings. These remain recorded, not suppressed or fixed; no clean-resource/shutdown acceptance. Native assertion/runtime errors other than those explicitly recorded shutdown allocation diagnostics fail the capture runner.

## Forever fill hidden after the idle bar — 2026-11-15

Symptom (live, survival searches and crafts, any player cast in Forever): the spark moved but the bar left of it stayed grey; pixels there were the 90% grey track over a faint blue.

Root cause: the HUD builds the idle bar first (`CastingBarState::default()`, the `forever_bar_background` path) and creates `CastingBarFill` then. The first player cast switches to `player_bar_background`, whose Forever track was an unnamed sibling frame created at that moment. Native children of one render layer draw in frame-ID order (`UiProjection::order_child_nodes`), so the newer track drew over the older fill. One-shot captures built the cast bar directly and never saw it.

Fix: the Forever track is the `CastingBarBackground` holder's own colour on both paths. Test: `ui-model/tests/player_cast_spark.rs` `forever_player_cast_after_an_idle_bar_keeps_its_fill_on_top_of_the_track` replays idle then cast.

## Sources

- [Feature contract](../../specs/player-cast-feedback.md)
- Cached Retail Lua/XML and local FlareUI references cited above.

## See Also

- [[godot-conversion]] — native client and UI projection
- [[asset-pipeline]] — local CASC and texture loading
