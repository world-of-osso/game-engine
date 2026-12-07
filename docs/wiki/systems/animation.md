# Animation

The animation system adapts M2 bone tracks to Bevy `AnimationClip`/`AnimationGraph` playback. WoW sequence policy remains in `M2AnimPlayer`; Bevy evaluates and blends joint poses before transform propagation. Transitions always crossfade — never snap.

## M2 Bone Animation

`bevy_curves.rs` builds one Bevy clip per supported M2 sequence. A custom Bevy curve samples the existing translation/rotation/scale track semantics, so Bevy owns curve evaluation and blending instead of a model-level loop writing every joint. Curves blend raw TRS first; their commit step applies the existing local pivot correction:

```text
translation + pivot - rotation * (scale * pivot)
```

This ordering preserves pivoted mid-crossfades. `bevy_player.rs` retains prebuilt clips for every sequence but uses three stable clip nodes: current, outgoing, and snapshot. Sequence changes replace only clip-handle payloads, leaving graph topology, masks, and weights fixed. Current and outgoing nodes retain independent seek times even when they use the same sequence. Unchanged handles do not modify the graph asset. On a re-transition, `PivotEvaluator::commit` has already retained the last blended raw pose before pivot correction and billboards; the player replaces its snapshot clip with that pose, then blends it to the new sequence. It seeks paused clips from `M2AnimPlayer`; the controller remains the single WoW sequence/time clock.

Bevy runs animation in `PostUpdate` before transform propagation. This replaces custom M2 pose evaluation, but it is still part of the windowed render application—not a separate 60 Hz animation worker. Native `--screen m2debug` at `206f844f` rendered `data/models/126487.m2`: its semantic scene reported `is_displayed=true`, a retained screenshot exists, and paired entity trees record 25 changing bone positions. The `--screenshot-regression` route bypasses this custom animation plugin, so it is not animation proof.

### Supported boundary

Current runtime supports sequence-local translation, rotation, and scale tracks with linear vector interpolation and quaternion slerp, weighted loop variations, crossfades, and pivots. M2 global sequences and other parsed interpolation modes are not currently part of this bone runtime; the adapter keeps that existing boundary explicit rather than fabricating support.

Camera-facing spherical billboards remain a frame-driven pass after Bevy animation and before transform propagation. Animated lights remain render-facing. Commit `c3e28125` still evaluates authored model-light tracks every update, but compares its four owned `PointLight` fields and uses conditional visibility assignment before mutating components. Constant tracks no longer emit changes; color, intensity, range, radius, and visibility changes still apply. Two focused regression tests cover both boundaries. Existing joint entities preserve attachment and skinning identity. Replicated gear and face updates retain this animated rig; a mount or race/sex identity change replaces it, and dismount restores the character model before deferred customization.

M2 models store animation sequences inline in the MD20 header (legacy) or in external `.skel` files (HD models, loaded via the SKID chunk). Each sequence has per-bone translation/rotation/scale tracks. Animation data is parsed in `src/asset/m2_format/m2_anim.rs`.

HD models store 422+ sequences in the SKB1/SKS1 chunks of a `.skel` file. The parser (`load_skel_data()`) handles both inline and external paths transparently.

Bone indices in vertex data are global skeleton indices. The skin file's bone lookup table is used only to remap per-submesh local indices to global indices via `remap_bone_indices()`.

## Weighted Loop Variations

`variation_next` links candidates with the same animation ID; it is not a temporal successor. Previously the wolf advanced Stand indices2→9→10→11 and looped the terminal rare variant indefinitely. At each looping boundary the runtime now starts at variation0 and draws from signed authored `frequency` weights. This applies to linked looping families generally, not just Stand. Unlinked single sequences wrap normally; non-looping jump/emote completion does not draw variants. Invalid links, cycles, negative weights, and multi-variant families with no weighted positive-duration candidate are explicit errors—not uniform-weight fallbacks.

A weighted zero-duration variant plays for no time. WebWowViewerCpp `animationManager.cpp:838-921` makes it current at the boundary and re-rolls on the next update because its time already reaches its duration; one roll over the positive-duration candidates is the time-exact equivalent. `pa_redbird_stand.m2` (FDID588287) Stand: variation0 3333ms weight2184, variation1 0ms weight30583, so Stand variation0 loops. Both clients share `asset::m2_format::m2_variation::VariationFamily` (`736ed0f6`); before it Godot logged `M2 variation 1 has zero duration` every frame and froze the bird, and Bevy panicked.

Wolf FDID126487 has46 inline sequences. Stand indices2/9/10/11 carry weights30445/1092/1170/60 (total32767), and all four replay ranges arezero. Exhaustive deterministic rolls reproduce those exact counts. Per-entity SplitMix64 streams with rejection sampling avoid synchronized/global RNG state; tests inject rolls directly. Large elapsed updates consume each crossed boundary and preserve remaining time and crossfade progress; a120-second update matches partitioned updates. Multi-variant catch-up requiring4096or more shortest-duration boundaries is rejected before changing playback, rather than silently discarding time. Single-clip wrapping remains constant-time.

Replay bounds are parsed and retained, but nonzero replay scheduling is not implemented or claimed. Alias behavior is unchanged; alias links are not treated as variation links. This correction does not add NPC locomotion-state generation. A bounded native capture confirms surrounding named-wolf integration only; exact weighted behavior and terminal recovery remain regression-test evidence, not a measured long-run howl distribution. Parser/runtime proof lives under `data/diagnostics/wolf-nameplate-equipment-20260909/`.

## Crossfading Rules

- Transitions must always crossfade. Never snap between poses.
- `blend_time` comes from M2 sequence data with a **minimum of 150ms** for movement transitions.
- A re-transition starts from the last Bevy-evaluated raw pose, not the former source sequence. `aaec3864`/`a495893f` replace the historic `a6a5d917` `x0→4→16→20` jump. `5de8e843` proves zero-elapsed and repeated-interruption continuity for translation, rotation, scale, and a nonzero pivot in actual Bevy evaluation; `4d832318` makes the rotation assertion invariant to equivalent quaternion signs.

| Transition | Blend time |
|------------|------------|
| Stand ↔ Walk/Run | 150ms |
| Walk ↔ Run | 200ms |
| Any → JumpStart | 80ms |
| JumpStart → Jump | automatic (clip end) |
| Jump → JumpEnd | 80ms (on ground contact) |
| JumpEnd → Stand/Walk | 150ms |

Running landings (`JumpLandRun`, ID187) remain in the jump state machine until their clip completes, then crossfade into Run. Commit `3f331032` makes the jump-entry guard *exclude* ID187: treating an unfinished running landing as an active jump restarted JumpStart on the next frame. A production-system regression advances Start → Jump → unfinished/completed JumpLandRun → Run, checking that landing never restarts and the movement crossfade remains at least150ms; its final focused run passed 20 tests. Native player-motion verification remains pending.
| Walk ↔ Shuffle (turn in place) | 150ms |
| Walk ↔ WalkBackwards | 200ms |

## WoW Animation IDs

`ANIM_*` constants are defined in `src/rendering/model/animation.rs`. Key IDs:
- `0` — Stand (idle)
- Walk 4, Run 5, WalkBackwards 13; ShuffleLeft 11 and ShuffleRight 12 are used for idle turns, not ordinary ground strafing.
- Jump IDs: JumpStart, Jump (loop), JumpEnd

Combat and spell IDs come from `AnimationData` (WMVx `animation-names.csv`):

| Group | IDs |
|---|---|
| Attack | 16 Unarmed, 17 1H, 18 2H, 19 2HL, 87 AttackOff |
| Parry | 20 Unarmed, 21 1H, 22 2H, 23 2HL |
| Other melee | 24 ShieldBlock, 30 Dodge |
| Wound | 9 CombatWound, 10 CombatCritical |
| Ready | 25 Unarmed, 26 1H, 27 2H, 28 2HL |
| Spells | 51/52 ReadySpellDirected/Omni, 53/54 SpellCastDirected/Omni, 55 BattleRoar, 124/125 ChannelCastDirected/Omni |

The Bevy constants for these clips (`ANIM_SPELL_CAST_DIRECTED` 51, `ANIM_ATTACK_1H` 46, and so on) do not match that table and were not used.

## Native Godot combat and spell actions

`godot/rust/src/animation/action.rs` layers one action clip over locomotion.

- **Blending.** The clip fades in and out over its M2 `blend_time` (at least 150 ms). Replacing it mid-play crossfades from the pose it reached and keeps the layer weight, so there is no pop.
- **Bones.** Upper-body bones (the subtree of key bone 4 SpineLow, `AnimKitBoneSet` 1) always take the action. Lower-body bones take it only while locomotion is Stand, Ready or SwimIdle, so a swing on the run keeps the run legs.
- **Priority.** Spell kit clips outrank melee swings and hit reactions, so an auto-attack swing arriving mid-cast does not cut Battle Shout's roar.
- **Loops.** Held loops (precast, channel) persist until `stop_action`.
- **Missing clips.** A clip the model lacks follows `AnimationData.Fallback`; a chain that reaches Stand plays nothing.

`world_combat.rs` drives the layer from the server's `CombatEvent`:

- **Swing.** The attacker plays its main-hand weapon class swing. Inventory type 17 is 2H, and 2HL for polearm (6) and staff (10) subclasses; 13/21 is 1H; no weapon is unarmed (the same inventory-type rule as WoWee `resolveMeleeAnimId`).
- **Victim.** The victim reacts with Wound 9, Crit 10, Dodge 30, Parry by its weapon class, or Block 24. A miss plays nothing.
- **Stance.** While `CombatStatus` is set, a standing unit's Stand becomes its Ready stance, or that stance's fallback: training dummies lack 25, which falls back to Stand. Players and creatures both get this.

Spell kit clips come from [[spell-visuals]].

Proof:
- `animation/action_tests.rs` on HumanMale HD:
  - the fade-in and one-shot return to the exact locomotion pose
  - upper-only on the run: legs identical to Run
  - mid-play replacement continuity
  - held precast loop
  - fallbacks (117 → 87, 47 → none)
  - spell-over-swing priority
- `world_combat.rs` tests: weapon class to clip ids, stance, reactions.
- Live `godot/tests/spellcast_anim.gd` (see [[spell-visuals]]): warrior Attack1H swings and the dummy's CombatWound on a private server, recorded to `data/diagnostics/spellcast-anim-2026-09-29/`.

## Native Godot locomotion boundary

`d3593762` shared the former direction-only selector. Its ground strafe IDs 11/12 are superseded by the [Retail-backed selector](#retail-strafe-animation-and-model-yaw).

`2df84899` adds native authored-ID selection: it selects variation 0, preserves time, active variation, and pose for an unchanged family request, preserves the blended outgoing pose on a loop-mode change or interruption, and leaves playback unchanged for a missing ID. The missing-API RED is `/tmp/claude/native-animation-authored-id-red.log`; four targeted tests are GREEN (`/tmp/claude/native-animation-authored-id-green.log`). It exposes read-only `current_animation_id`, returning `-1` while no model is bound. Existing Death semantics remain separate: first authored Death, non-looping, final-pose hold, once per NPC life; resurrection and replacement do not rearm it.

`bca569a5`'s real-input fixture reads the selected ID and bones but does not select clips. Its Vulkan RED ends `Held W did not select authored Run 5: 0` (`/tmp/claude/native-locomotion-input-red-2df84899.log`). `de3c0835` wires original local `PlayerMovement` direction/running/swimming through the shared selector after prediction and world advance, targeting only the local body. `a9c1bfbb` corrects its status marker; the later authenticated CLI `charselect` and `inworld` fixtures both exit 0 and validate `0 → 5 → 0` with clean shutdown (`/tmp/claude/screen-cli-charselect-runtime-a14c841e.log`, `/tmp/claude/startup-inworld-runtime-668015c5.log`). `4df9b1e2` adds an idle-Space fixture, initially RED because authored JumpStart 37 was absent (`/tmp/claude/jump-input-runtime-red-4df9b1e2.log`). `8bebf2c4` implements local JumpStart 37 → Jump 38 → JumpEnd 39 → movement; `7a6ac0d5` wires it; and `dac0ab3e` makes input release independent of airborne clip duration. `f990867f` adds running-landing fixture coverage and `5a698a23` drains jumping input from the landing boundary. After `23c8f08f` fixes yaw-relative forward validation, the actual root-launcher in-world runtime exits 0 (`/tmp/claude/running-jump-runtime-23c8f08f.log`): W+Space selects 37 → 38 → 187 → 5 → 0, changes body motion, rises, resumes displacement, emits decoded forward-running jumping then nonjump input, and becomes quiet after release. Idle Space and grounded Walk/Backward/Left/Right still pass; production remains unchanged at `dac0ab3e`. `93f38c13` adds actual idle right-drag coverage but its runtime RED observes yaw delta `-0.12`, expected turn 12, and Stand 0 (`/tmp/claude/idle-turn-runtime-red-93f38c13.log`). `167ef65b`/`8ee6c5ea` select idle turns from normalized consecutive facing deltas at an inclusive 0.02-radian threshold; six targeted tests are reported GREEN. The rerun reaches unchanged left orbit and both right drags: 60 samples each, authored 11/12 with changed bones after 150 ms, then Stand 0 (`/tmp/claude/idle-turn-runtime-8ee6c5ea.log`). It exits 101 later at WMO 108238 group 38 material 52 unsupported shader 5; bounded turn assertions are reached, but the whole runtime is not PASS. Verifier649 is asynchronous. No remote protocol was added: original remote entities still lack `MovementState` and remain Stand. The selector intentionally does not infer displacement: a local W held against a wall can remain Run. `d7dae274` is test-only: it types the fixture screenshot image; native production is unchanged. The actual cached `azeroth(32,48)` runtime exits 0 (`/tmp/claude/swimming-runtime-typed-image.log`): X=-8558, dry Z522 → deep Z500 → dry Z522, real W/S/Space, 5 → 42 → 41, changed bones after 150 ms, SwimBackwards 45 (not SwimLeft 43) → WalkBackwards 13 → Stand 0. Wet Space is suppressed stationary and moving; decoded UDP orders swimming false → true → false and becomes quiet after release. Main read the rendered deep-water PNG: it shows the swimming body and terrain, but no water surface; the verifier inspected PNG metadata only. Historical compile/parse failures were fixture/test errors, not production REDs. The verifier reran native `cargo fmt --check` and `cargo check -p game-engine-network --example native_input_fixture`, both exit 0, but did not rerun the default or runtime fixture. Water rendering, lateral swimming, speed, floating physics, real-server behavior, parity, and full conversion remain unproven.

Full-fluid behavior, performance, and full conversion remain open.

## Retail strafe animation and model yaw

The table is for an ordinary player body, not a vehicle, a special strafe mode, or a speed/sprint override. Positive yaw turns left in Godot. Yaw is relative to logical unit facing, never to the camera.

| Horizontal flags | Ground yaw | Walking clip | Running clip | Swimmer final clip (yaw 0) |
|---|---:|---|---|---|
| None | 0° | Stand 0 | Stand 0 | SwimIdle 41 |
| Forward | 0° | Walk 4 | Run 5 | Swim 42 |
| Backward | 0° | WalkBackwards 13 | WalkBackwards 13 | SwimBackwards 45 |
| Strafe left | +90° | Walk 4 | Run 5 | SwimLeft 43 |
| Strafe right | −90° | Walk 4 | Run 5 | SwimRight 44 |
| Forward + strafe left | +45° | Walk 4 | Run 5 | SwimLeft 43 |
| Forward + strafe right | −45° | Walk 4 | Run 5 | SwimRight 44 |
| Backward + strafe left | −45° | WalkBackwards 13 | WalkBackwards 13 | SwimBackwards 45 |
| Backward + strafe right | +45° | WalkBackwards 13 | WalkBackwards 13 | SwimBackwards 45 |

**VERIFIED — Retail 12.1.5.70688 original image.** Symbol names in parentheses are inferred from the older `wowdecomp15890` counterparts, not Retail symbols.

- `0x142121490` (render-facing helper called at `PreAnimate` `0x142120d20:0x14212101d`): `0x1421216dd–0x142121700` gates out swimming/flight (`0x400001100000`). `0x14212174f–0x14212176b` tests strafe (`flags & 0xc`) and takes π/4 if `flags & 3`, else π/2. The two float loads read `0x1443778a0 = 0x3f490fdb` and `0x144377ba8 = 0x3fc90fdb`, respectively. `0x142121779–0x1421217bb` gives positive yaw iff `strafe_left XOR backward` on the ordinary branch. `0x142121808–0x142121839` chases the normalized target `unitFacing + offset`. The alternate branch at `0x14212178a` checks additional animation-state bits and does not establish ordinary player behavior.
- `0x142121340` (`SmoothFacingAngle`): `0x14212139d–0x1421213d5` bounds the starting yaw relative to logical facing to `1.570482254` rad. `0x142121426–0x142121442` passes `20.0` s⁻¹ and frame seconds to `0x1439c6390`: `k = 20 × dt`, damping `1 / (1 + k + 0.48k² + 0.235k³)`, derivative carried frame to frame. `0x1439c6445–0x1439c6475` clamps overshoot and clears the derivative on arrival (epsilon `1e−5`); this is not a fixed degrees-per-second turn. `0x142121447–0x14212147a` blends the result toward target. The non-strafe movement branch at `0x14212185c–0x1421218a6` lowers the blend weight by `2.5 × dt`; idle admission is separate at `0x14212183e–0x14212185a` and `0x1421218bc–0x1421218e5`.
- `SmallFn_1421274a0` (`UpdateMovementAnimKit`): `0x142127a8c–0x142127b71` selects backward before strafe on the ordinary path, otherwise left/right before the forward column. `0x142127bbc–0x142127bc9`, `0x142127c38–0x142127d57`, and `0x142127efb–0x142127f3b` select one of three speed rows (twice walk speed and 11 yd/s initially; available model sequence speeds can adjust the thresholds). The last range calls `SmallFn_14212fee0` (`0x14212fee0–0x14212ff18`), which reads a 16-bit ID. Direction columns 0–3 are forward, backward, left, right. Registered entry fragments: `work/decomp/12.1.5/src/internal/SmallFns1215-098.cpp:9073–9140,16170–16220`. Secondary source: `wowdecomp15890/WoW/Source/Object/ObjectClient/UnitAnim_C.cpp:45–49,2001–2075`.
- `0x1421282b0` (`SelectAnimationSet`): `0x142128430–0x14212848d` selects table column 2 when swimming (`0x100000`, ordinary unmounted row). The first four IDs of each walk/run/sprint row at **`0x14487d158`** (ground) are `(4,13,4,4) / (5,1146,5,5) / (143,1146,143,143)`. At **`0x14487d1c8`** (swim, idle 532) they are `(544,546,536,538) / (540,546,536,538) / (542,546,536,538)`. Thus 11/12 are ground *idle-turn* entries, not its strafe columns (`0x14212815a–0x14212818c`).

**INFERRED — effective clip on the ordinary humanoid and engine scope.** The ordinary backpedal uses the low-speed row, 13; Retail can request 1146 at higher backward speeds. `AnimationData.csv` (12.1.5.70448) gives swim fallback chains `532→41`, `544/542→540→42`, `536→43`, `538→44`, `546→534→45`. The cached HumanMale HD 1011653 skeleton has 41–45 but not those higher swim IDs. `movement_animation_data.rs` selects the table above for the engine's existing walk/run and swim gaits, not Retail's dynamic speed rows or model-specific tables. It applies the byte-backed chase and return blend to the model's relative yaw, including a return to neutral when input stops; it does not port Retail's separate idle twist/upper-body solver. No stance, camera, collision, jump landing, or clip-crossfade policy is replaced. `~/Repos/wow_client` was not present in this environment; the older matching decomp is corroboration only.

**VERIFIED — Native Forever ground strafe, November 18, 2026.** At fixture revision `a24bceeb6`, two Vulkan clients on private UDP 5899 observed both lateral strafes, forward-left and backward-right. Both saw the expected clips, changing bones, an unchanged unit-root yaw, and a return to Stand 0 at neutral model yaw. Captures, crop coordinates, and traces: `/syncthing/AgentShared/2026-11-18/strafe-turn/`. The observer fixture as a whole exited 1: its separate idle jump observed 37 → 39 without observing 38. Running jump observed 37 → 38 → 187. The ground capture does not verify in-water pixels or speed-tier parity.

## Remote jump clip timing

**VERIFIED — rebased two-client trace (November 19, 2026).** On engine `df9c076b2`, server `25f216be69`, shared `7553476`, the stationary HumanMale HD observer received `FALLING | JUMP_STARTED` with no horizontal bits and selected 37. It switched to 39 on the clearing snapshot at 775 ms of JumpStart; the mover's own physics reached contact at 808 ms of that clip. In the same run the observer's running 37 lasted 816.7 ms and went directly to 187; the mover's running jump lasted long enough to show 38. The server's 0.3 yd grounded snap threshold cut the replicated jump interval at both ends; an above-floor report inside that band did not count as airborne. The server now keeps accepted above-floor jump reports airborne. It clears the jump at floor contact or when a report ends the jump with accepted feet inside the existing grounded tolerance. The client selects clips from the received flags, not the interpolated transform, and the JumpStart completion branch has no speed test. The live run alone does not attribute the full 33 ms difference to the snap threshold rather than snapshot cadence.

**VERIFIED — Retail 12.1.5.70688 bytes and authored data.** In `/home/osso/Projects/wow-retail-decompile/Wow70688.decrypted.exe`, `0x14208f042–0x14208f074` loads the takeoff and loop IDs from animation-set offsets `+0x2a/+0x2c` and calls movement kit type 3. The ordinary ground set at `0x14487d158` holds 37, 38, 39, 187, 40 at offsets `+0x2a` through `+0x32`. The kit table at `0x143d949b8` maps type 3 to AnimKit 42; `0x142128b85–0x142128bc5` binds its second clip before the separate speed-scaling branch at `0x142128c91–0x142128cb8`. The local 12.1.5.70448 `AnimKitSegment.csv` rows 21 and 22 describe segment 0 as a one-shot and segment 1 as held, starting on segment 0's end with zero delay. Retail computes time to authored completion at `0x1420e8c90–0x1420e8d4c` (`SmallFns1215-097.cpp`, `SmallFn_1420e8c90`); `0x1420e78d0–0x1420e796a` matches the ended segment and schedules its successor. The landing handler takes the no-horizontal branch at `0x142128e91–0x142128ecb` (idle clip at `0x14212906e–0x142129076`); the separate moving branch reads 187 at `0x142128f76` for the ordinary ground set.

| Retail body / skeleton FDID | JumpStart 37 (ms) | Jump loop 38 (ms) | JumpEnd 39 (ms) | JumpLandRun 187 (ms) |
|---|---:|---:|---:|---:|
| Human male 1011653 / 2138400 | 833 | 1000 | 1000 | 833 |
| Draenei male 1005887 / 1685880 | 1000 | 1000 | 1000 | 966 |
| Goblin male 119376 / 2184754 | 700 | 1000 | 1300 | 333 |

The values are the base variations in the local `wow` product skeleton `SKS1` tables. HumanMale 37 and 38 both have zero authored movement speed and 150 ms blend-in. **INFERRED for Retail flat play:** the recovered ordinary ballistic arc lasts about 825 ms (`swim_exit_jump.cpp`, `0x14388b790`; `swim_exit_ballistics.cpp`, `0x14388af60`), so landing can preempt 833 ms JumpStart. There is no requirement for a one-frame loop on a short jump. Retail was not run. The fixture chooses Goblin to require an airborne loop during ordinary idle and running jumps, and Draenei to require immediate landing from an unfinished start. Neither the engine's clip clock nor its interpolation is altered to make the fixture pass.

**VERIFIED — rendered two-client checks (November 19, 2026).** Engine `6a4f19f76`, server `42b456b6c6`, protocol `7553476`: the observer saw Goblin idle 37 → 38 → 39 and running 37 → 38 → 187 while forward input was still held. On the same terrain, Draenei idle played 37 → 39 → 0 without 38. Both clients exited 0 in both private worlds; the Goblin run also retained the ground-strafe checks. Traces, source and binary hashes, and captures: `/syncthing/AgentShared/2026-11-19/remote-idle-jump/`.

## Native Godot replicated NPC locomotion

`90caca32` ports Bevy `sync_npc_motion_animation`. The native bridge's `UnitSnapshot` carries the replicated `CreatureMotion`, the server's `MOVEMENTFLAG_FORWARD`/`MOVEMENTFLAG_WALKING` state for creatures. `WorldUnits` maps it directly: Still → Stand 0, Walk → Walk 4 and Run → Run 5. It selects the clip on the NPC's `NpcModel/M2Animation` only when the ID changes. Snapshots repeating the same motion every 50 ms therefore restart neither the clip nor its crossfade (`max(blend_time, 150 ms)`, starting from the outgoing pose). Death keeps its pose. A replaced visual applies the motion again.

Proof:
- A UDP wire test covers a stop that changes only the motion.
- A test on Riverpaw 3886641 checks Stand → Walk → Run → Stand: crossfades are at least 150 ms, the pose is continuous, and time is not reset on repeated snapshots.
- The live fixture is `godot/tests/npc_locomotion.gd` on the dev server (`NPC_WALK_ACCOUNT`/`NPC_WALK_PASSWORD`/`NPC_WALK_CHARACTER`). It turns the character toward a wandering creature, asserts Walk 4 while it moves and changed bones over 12 frames, then Stand 0 once it stops. The run is `/tmp/claude/npcwalk-live-6.log`, exit 0.

Interpolated feet trail the server. After a stop, one 250 ms sample can still cover up to 1.2 yd while Stand plays, so the fixture tolerates one such sample. Wanderers only walk, so Run 5 has no live coverage yet. Players carry no `CreatureMotion`; other players animate from `PlayerMotion` (next section).

## Native Godot remote player locomotion

The server replicates each player's `PlayerMotion` bits from the applied `PlayerInput` and authoritative gravity (game-server spec `docs/specs/player-motion.md`). `WorldUnits::update_remote_locomotion` uses both axes in those bits; the local player uses both axes of its predicted intent. Both select the [same clip and model yaw](#retail-strafe-animation-and-model-yaw). The existing direction vector carries both axes for a diagonal, without changing the position or yaw report. The server's facing-dot thresholds (`±0.5`) give that same forward/backward speed class because the diagonal's facing dot is `±cos(π/4)`. No protocol fields or flags are added. The rendered yaw stays on the visual child; interpolation, camera and input use the unit root. The flags carry no idle turn state: consecutive samples of replicated Rotation drive the unchanged ±0.02-radian idle-turn selector. The first sample does not turn; moving, jumping, swimming and flying outrank idle turns.

Proof:
- `godot/network` wire test: a strafing jump then its stop reach the host over UDP.
- `animation/remote_player_tests.rs` on HumanMale HD 1011653: replicated clips/yaw, ≥150 ms crossfades, no restart when input changes but the clip stays Run, and running jump 5 → 37 → 38 → 187 → 5 → 0.
- `godot/tests/remote_player_motion.gd` (mover/observer, private UDP, Forever) checks yaw on the model and logical root, advancing bones, diagonals and return to neutral. The historical Shuffle 11/12 strafe trace in `/tmp/claude/remote-motion-observer.log` describes the old implementation.

## Native locomotion interruption and real-time blending

The native controller in `godot/rust/src/animation/mod.rs` retains the original Bevy jump sequence and running-landing choice (`src/rendering/model/animation/runtime.rs` before retirement): 37 → 38 → 39/187 → movement. The shared [player selector](#retail-strafe-animation-and-model-yaw) chooses the directional swim clips. Native water entry now preempts every jump/landing phase; unjumped local airborne movement selects Fall 40 and returns directly to ground movement. Local idle turning uses consecutive normalized facing deltas, selecting ShuffleLeft 11 / ShuffleRight 12 at ±0.02 radians; this is the existing native policy, not newly verified Retail turn behavior.

Every destination uses its M2 `blend_time` with a 150 ms floor, including jump clips. Interrupted blends snapshot the currently evaluated base pose, preserving the outgoing mixture rather than restarting from an unblended clip. Clip playback follows movement speed; blend elapsed time remains wall time. Outgoing sequence clocks retain their own authored movement-speed pacing.

`animation/jump_tests.rs` covers concrete state sequences, half-blend weights, water interruption during each jump phase, fall/swim/turn reversal, and a 2×-paced Run with a 200 ms wall-time fade. `animation/remote_player_tests.rs` covers replicated jump and swim using the same controller. The offline HumanMale HD jump/water capture fixture emits skinned body vertices and sequence/weight records; evidence belongs in canonical `data/diagnostics/locomotion-2026-10-06/`.

Remote airborne motion now uses FALLING for both jumps and unjumped falls, plus JUMP_STARTED (bit 63 of the existing `u64`) for an airborne interval that began with a jump. Retail `MovementInfo.h` separates FALLING and FALLING_FAR, while `MovementHandler.cpp` handles CMSG_MOVE_JUMP separately: falling phase does not identify jump origin. The marker preserves that distinction without misusing FALLING_FAR. The server derives it from its existing takeoff impulse and clears it on touchdown, water entry or flight. No field was added; bincode's variable-width jump flags grow from 3 to 9 bytes, while unjumped FALLING stays 3 bytes. Motion is still written only on change. `remote_player_tests` covers Fall 40 → Run 5, repeated airborne snapshots, interrupted-pose continuity and unchanged jump sequencing; the UDP bridge test carries both kinds of airborne motion. This is targeted CPU/transport coverage, not live two-client ledge or rendered scene parity.

## Generated Character Animation

For original (non-WoW) generated characters, the same crossfade logic applies but clips come from Bevy `AnimationClip` assets (glTF) rather than M2 tracks. An additive breathing layer (Chest + Spine2 + Clavicles, ~2° pitch on 3s cycle) runs on top of all base movement animations. See [character-generation.md](../character-generation.md).

Three skeleton templates share animation sets: Humanoid (~25 bones), Digitigrade (~30 bones), Quadruped (~30 bones). Bone scaling at load time allows multiple races to share the same clips via rotation-only retargeting.

## NPC Animation LOD

Replicated NPCs use the full animated M2 attachment path with their exact display skin FDIDs. Server commit `02a4487` loads `creature.orientation` and replicates its authored spawn heading as logical `Rotation.y = orientation + π/2`; `NpcVisualRoot` retains display scale and rotates M2's +X forward axis by -π/2. This covers authored idle orientation only, not arbitrary runtime AI heading. Its `NpcModel` child owns `M2AnimPlayer`/`M2AnimData`; joints and meshes remain under the existing grounded model root. No player marker or default torch is added. Actual sheep (display 503) and HumanMaleHD (display 3167) fixtures advance bone transforms through Bevy playback. HumanMaleHD's local skeleton contains 216 bones and 422 sequences; Stand index 0 lasts 2667 ms and has 127 varying translation/rotation tracks. `sync_npc_motion_animation` feeds the replicated `CreatureMotion` as the model's `MovementState` (Stand/Walk/Run). Bounded native evidence records 422 changed NPC bone transforms; this supports idle playback, not locomotion-state generation or universal visibility/LOD coverage. See [[npc-motion-validation]].

Replicated NPC models carry an `AnimationLod` chosen each frame in `Update` before `sync_m2_animation_players`, from the model's `GlobalTransform` distance to the `WowCamera` and whether any descendant mesh had `ViewVisibility` set in the previous frame: on screen and within 30 yd samples every frame, 30–60 yd samples every other frame (staggered by entity index), beyond 60 yd or off screen is frozen. On a skipped frame the owner's Bevy `AnimationPlayer` stays stopped, so `animate_targets` evaluates no clips and writes no joints, and the subtree is not dirtied for transform propagation. The `M2AnimPlayer` clock and crossfades still advance, so a resumed NPC shows the correct pose immediately. A new binding ignores LOD until Bevy has evaluated its graph once (Bevy threads a graph the frame after it is added): before this, NPCs frozen since spawn — off screen or beyond 60 yd when they arrived — never sampled and stood in the bind pose. A 2026-09-24 native capture showed 39 of 60 replicated NPCs with every bone translation at rest while near NPCs animated. Models parented to an `NpcVisualRoot` and models carrying the `Doodad` marker are affected; the player model and debug scenes always sample. The Godot client applies distance bands that grow past the mid band (2026-11-07): within 30 yd every frame, then one frame in 2/3/4/6 at 30/38/46/54 yd, frozen beyond 60 yd or off screen. The bands are INFERRED data in `STRIDE_BANDS_YARDS` (`godot/rust/src/animation/lod.rs`): retail keeps a per-instance animation LOD level and the `animFrameSkipLOD` rule, but its distances and default level are unknown, so the table is the retune point. A model that is not sampling also stops feeding the momentum-sway tracker and restarts it when sampling resumes, so a frozen interval is not replayed as motion. A temporary probe at the Trade District pose counted 114 `WowAnimationPlayer.process` calls per frame, 25 of them sampling; the finer bands cut written poses from 1,703-2,054 to 1,438-1,727 per 60 frames (about 16%), and a paired Linux release A/B put `WowAnimationPlayer.process` at 0.34-0.36 of the client frame on master against 0.18-0.30 on the branch (the host was shared, so the ratio is the load-independent part). The Godot client applies the bands: NPCs through `World::apply_animation_lod`, whose in-view test is the doodads' CPU box-vs-frustum test on the model's batch-mesh bounds (a renderer `VisibleOnScreenNotifier3D` never reports on screen under `--headless`, which froze every NPC in headless fixtures), ADT doodads through the in-world doodad cull, which advances a doodad's bones and material animation only on its sampled frames by all the time owed since its last sample (`DeferredClock`), so a resumed doodad is at the current clock time. Spec: [npc-animation-lod](../../specs/npc-animation-lod.md).

Motivation: in Goldshire the 100 yd server interest sphere holds ~83 creatures (~6,400 bone entities); before this, all of them were sampled and propagated every frame regardless of view. See [[movement-performance]].

## Key Files

- `src/asset/m2_format/m2_anim.rs` — bone track parsing, sequence parsing
- `src/rendering/model/animation.rs` — ANIM_* constants, WoW sequence/crossfade state machine, Bevy registration
- `src/rendering/model/animation/bevy_curves.rs` — exact M2 raw-TRS Bevy curves and pivot commit
- `src/rendering/model/animation/bevy_player.rs` — target/graph binding, paused controller seeks, and deferred binding teardown
- `src/rendering/model/animation/lod.rs` — NPC distance/visibility sampling rate

Billboard targets stage the pivot-corrected Bevy result in `SphericalBillboard.pending_pose` rather than writing an intermediate `Transform`. The existing post-animation billboard system consumes it, applies valid camera-facing rotation, and conditionally writes the final transform once. Unsampled billboards retain their current scale; sampled raw poses still apply when the camera is missing or vertical-degenerate. `RawBonePose` remains the pre-pivot blend snapshot source. This avoids raw-pose→billboard rewrites falsely invalidating a settled transform (`71535eed`; focused real-Bevy RED3→GREEN8). See [CPU investigation](../investigations/movement-performance.md).

Sequence-local constant TRS tracks fold to the existing fixed raw-pose curve when every channel is non-global and has at most one timestamp and one value in the selected sequence. Missing sequences use the existing sampler defaults. Varying/global tracks retain normal sampling; targets, joints and blending remain intact. At `50454f89`, 87 scoped animation tests and fmt/check passed. Catalog construction improved in characterization; the clock-confounded native pair establishes no additional steady-state CPU gain. See [CPU investigation](../investigations/movement-performance.md#constant-curve-follow-up).

## SKPD parent animation banks — 2026-10-31

Kokia Blazehoof's model 1630402 uses child skeleton 1834492, which has no Death clip, and parent 1830371, which has a 1900 ms Death clip. WebWowViewerCpp `animationManager.cpp:101–127,392–405,410–413,472–490` selects the child sequence first; if absent and not in PABC, it uses the parent's full bone definitions, including hierarchy, pivots, flags, tracks and global clocks.

The original native player sampled compatible parent banks and adjusted local positions for the parent/child bind-pivot difference. In a local census of 3,193 available of 9,471 Retail creature-display models, 31 had SKPD parents: six had different parent indices and one additional model had different affine flags. Unavailable models were not counted.

### Independent affine palette — 2026-12-06

VERIFIED (reference-client endpoints): WebWowViewerCpp `1a8cccbeffc46231c6497e6b3f5bfbf3507d8071`, `animationManager.cpp:392–494` selects the current bank's parent indices, flags and pivots; `m2Animation.comp.slang:287–313` independently emits the model-space indexed skin matrices. The native child skin uses inverse binds `T(-child_pivot)`. For an inherited skin matrix `M`, install a full native global bone pose `M * T(child_pivot)`. The original child hierarchy, indices and attachment offsets remain unchanged: the attachment receives `M * T(attachment_position)` (`m2Object.cpp:667–687`). The parent bank is admitted if its index domain is complete and acyclic and its independent palette contains only supported billboard modes. Unsupported banks retain child clips and the once-per-model warning.

INFERRED (approved transition policy): `pose_frame.rs` keeps same-bank TRS blending, composes cross-bank endpoints using their respective hierarchies and flags, then blends their affine columns with the existing authored blend clock. A transition interruption retains the reached pose, including shear, instead of decomposing it. Action layers use the same palette representation. Full overrides are cleared on return to child-local playback. Client foot IK writes child-local TRS and does not run against the independent palette. The exact Retail cross-bank blend is not established by WebWowViewerCpp; it proves same-bank variation blending only (`animationManager.cpp:832–855,879–913`, `animate.h:363–393`). See the [animation contract](../../specs/m2-animation-inheritance-attachments.md).

VERIFIED (local Retail asset bytes and behavior): tests at `e10928caa` compare every bone's model-space skin matrix and attachment offsets against a separate parent-first matrix calculation at the start, midpoint and end of embedded Death; child Stand→Death→Stand and repeated interrupted transitions also pass for all seven. Differences are 39/1 parent indices/affine flags for 1738454, 39/2 for 1029309, 3/0 for 1699583, 1/0 for 1786170, 9/0 for 1786229, 14/0 for 1934101, 0/1 for 1968587 (bone166, parent3, flags0→7). The 110-animation suite passes; follow-up `218450ba2` passes all 10 parent tests including unsupported-mode, cyclic/incomplete palette, PABC and Kokia controls. `fa0fcdc71` extends the native fixture to verify return to the child after the full palette is cleared.

VERIFIED (native captures): pinned Godot m2debug, private Xvfb/OpenGL compatibility renderer, 1920×1080, old `0285044fe` and candidate `218450ba2`. All three 220-bone models 1738454, 1029309 and 1968587 (display92190) previously lack Death and stay in Stand; after they select inherited Death ID1 and hold the exact 2666 ms endpoint. Native zero-elapsed forward/reverse/interrupted palette checks, first authored attachment alignment in parent and mixed poses, and child-restoration checks pass for all three (47 attachment entries each). Before/after Stand and Death PNGs were inspected; all three matched Stand PNG pairs are byte-identical (SHA-256). Logs and images: `/syncthing/AgentShared/2026-12-06/skpd-parent/`. Direct live Retail comparison and uncommon concurrent action/momentum/kit cross-bank transition combinations are not measured.

## Authored parent contribution (A6) — 2026-10-15

The [A6/A7 contract](../../specs/m2-animation-inheritance-attachments.md) separates authored low bits from billboard bits. `m2_inheritance::select_parent` works on converted world-space skin matrices: case2 retains parent basis directions with model lengths; case4 retains parent lengths with model directions; case6 uses the model basis. Bit1 selects model translation; otherwise translation compensates around the parent's transformed child pivot. Roots never enter parent selection.

Native composition evaluates ancestors first, applies this selection before the child's pivoted animation, then billboards. Ordinary local poses and authored hierarchy remain intact. Only adjusted/billboard bones receive exact affine global-pose overrides: converting compensation back to local TRS would lose shear under a nonuniform parent. Godot's legacy global override API is currently needed for an exact affine palette; retire that use when Godot exposes an equivalent non-decomposing replacement. No warning suppression or alternate render path is introduced.

The non-gating local census is `data/diagnostics/m2-anim-2026-10-15/census.json`:83129 M2 +161 SKEL files,1171 with parented low-bit bones,341 with nonempty activation timeline headers. Headers alone are not proof of a toggling track. Runtime-added flags, modern inheritance contracts, nonuniform native palette measurement and A7 color/clock behavior remain explicit gaps in the spec.

A6 proof at19d9850e8: CPU3 RED→GREEN, native root/ordinary-descendant1 GREEN. `m2_inheritance_pixels.gd` opens the real m2debug stage, loads authentic125913 and fixes750ms. Clearing global overrides supplies the ordinary-hierarchy baseline; restoring at zero elapsed preserves clock/crossfade. Native bone67's tilted basis becomes identity while its transformed pivot stays fixed. Both1920×1080 PNGs were inspected in `/syncthing/AgentShared/2026-10-15/m2-anim/`; this is a same-binary branch counterfactual, not an old executable comparison. First capture attempt hit a fixture dictionary-key typo, corrected retry passed.

## Authored attachment participation (A7) — 2026-10-15

Attachment gates refresh shadow descendants when activation or the scene-tree generation changes. A single tree-change signal catches descendant additions, removals and same-count replacements; detached points still refresh on each sample.

MD20 and SKA1 records retain their trailing byte tracks. Samples use the owning model's current local sequence/time or its global timeline; absent samples start active1. Authentic solar spell1081566 and soul aegis971117 contain authored zero keys, independently observed in local bytes. No color-hiding conclusion follows from those keys.

Native animation players bind persistent authored points (including lookup aliases), publish activation on the point, and evaluate effective eligibility through every attachment ancestor. Ineligible children keep their existing continuous clocks but skip bone-pose writes and consume callbacks without dispatch/replay. Parent players tick before deeper children. Shadow recursion stores each geometry's original casting mode on first exclusion and restores exactly that mode on reactivation; equipment placement refreshes this state after relocation. Nodes are never removed, detached or hidden by activation.

Pre-change native measurement on the private solar-spell fixture: at parent0/99/100/199/200ms, child clocks20/40/60/80/100ms and native item visibility remained true; bone poses and double-sided shadows continued through inactive100/199ms (RED). The fixture retains authentic spell geometry/rig and actual production-loaded HumanMaleHD with item25; only three parent activation tracks are changed privately. The strengthened native fixture keeps the item on its original authored hand point, checks controls during the inactive interval, and asserts that the sequence-switch precondition really reaches inactive100ms. Actual HumanMaleHD `$SCD` callback RED independently demonstrates dispatch during ineligibility. These measurements establish native baselines, not reference-client color-pass or reactivation-clock behavior. External attachment keys and separate material/emitter evaluation remain named gaps in the [spec](../../specs/m2-animation-inheritance-attachments.md).

Post-integration8a1afc3b0 proof: native animation83 (including crossfade/root/billboard/event controls), attachment parser7 and inheritance3 pass; format check and native compilation pass without Rust warnings. Strengthened native solar-spell→HumanMaleHD→original item25 hand attachment passes: parent0/99/100/199/200ms yields pose/callback eligibility/shadows1/1/0/0/1, original casting mode2 restored, both controls always active, and actual inactive100ms→sequence1 reactivation verified. HumanMaleHD contains the authored marker; the actual marker dispatch/no-replay assertion is CPU action-playback proof, while the native fixture measures eligibility. No audible callback dispatch, reference-client raster or clock parity claim.

## Local material transitions (M2-MAT) — 2026-10-17

The [M2-MAT contract](../../specs/m2-animation-inheritance-attachments.md#m2-mat-approved-2026-10-17) keeps short-table selection separate from valid-empty channels. Master already selected timeline zero when a local playing index exceeded that individual track table; authentic165644/356426/125854 tint controls remain unchanged. Ordinary nonzero material interpolation now interpolates endpoints; mode0 still holds. M2-MAT-CUBIC remains an unproven material tangent/curve gap, not permission to copy camera spline sampling.

`godot/core/src/m2_material_transition.rs` samples each local sequence at its own clock, inserts empty-side defaults before blending, and composes alpha/weight and UV matrices only afterwards. Eligible channels are local and non-step. Rotation crossfades quaternions, never matrix elements. Global and step channels bypass transition blending. Interrupted blends capture eligible raw channels into model-sized buffers allocated at load time; repeated capture reads each old channel before replacing it. `AnimationState` owns those buffers and captures them before replacing an interrupted base transition. Native materials read that base state; a single transition-weight calculation serves both bones and materials. Action overlays do not drive material channels. Native capture proof uses authentic classic wings165644 in m2debug, with fixed base/global clocks, one face-on camera and32 settling frames; both art skins are selected through the production preview API.

Proof so far: ordinary mode2 returned0 instead of0.25 (RED); no-blend baseline failed both half-weight color and interrupted-pose controls (RED). Actual165644 base-state tests also reproduce the missing half blend and a zero-elapsed retransition pop (0.5500046→0). Pure sampler GREEN16 includes real tint/selection controls and a thread-scoped allocator test reporting zero allocations during100 frames with repeated snapshots. The integrated native animation subset passes85 tests. These are behavior failures/passes, not compilation checks. See `godot/core/tests/m2_material{,_transition}.rs`; no Retail cubic parity claim.

Native proof at20a220fa7: batch0 half-transition opacity changes0.5500046→0.43086034, with incoming75ms/outgoing208ms and weight0.5. Interrupted opacity0.53276777 is exactly retained at zero elapsed instead of dropping to0. Gold stays[0.86666673,0.7372549,0.38823533]. All eight original PNGs are1920×1080: half-blend pixels change50,391/56,262 (Modern/Forever), while both Hold controls are pixel-identical before/after. Originals, parameter readbacks, binary hashes and pixel counts live in `data/diagnostics/m2-material-2026-10-17/`. Baseline extension is c9d72c77c (current-only bridge), not a disabled branch in the new executable; both binaries use the same final capture fixture. No Retail cubic-material or multi-value-global timeline selection oracle is claimed.

## SmartAI unit emote commands — 2026-12-06

VERIFIED local TDB Feero4484 counter2=3 invokes list448404; row1 action5 sends emote15 to SELF 200ms after orientation. Active Emotes.csv 15 is `ONESHOT_ROAR(DNR)`, AnimID74; AnimationData74 fallback=0. Feero display2594 → model7661 → FDID1011653 HumanMale HD. TC local `ea5113cce9d3317cd9e65ea48f16608c0b0a5c17` SmartScript.cpp calls `HandleEmoteCommand` for selected units; Unit.cpp sends GUID+ID to the visible set rather than writing the persistent emote state. Server action5 was absent; the client previously only accepted limited social `EmoteEvent` values and held `UnitPose` states.

The new server→client `UnitEmoteEvent` carries actor entity and Emotes.db2 ID. `WorldUnits::receive_unit_emote` resolves the exact AnimID (no AnimationData fallback), then blends through the existing non-looping action layer. VERIFIED live RED: the first command reached Feero but a Combat-priority swing blocked Reaction-priority playback. INFERRED from TC's unconditional command, not verified Retail client-priority data: a scripted emote replaces the outgoing action; subsequent ordinary combat still uses existing priorities. The actual HumanMale HD regression tests swing→roar continuity, changed pose and return to Stand.

VERIFIED native Forever full quest976 on private UDP5931: action74 visible for seven captured frames, returned_action=-1, five authored loaded ambusher identities, earned credit and process exit0. The first green run also persisted credit after fresh relog despite the former fixture's false failure. Original1920×1080 captures, chronological 2× actor crop sheet, logs and binary hashes: `/syncthing/AgentShared/2026-12-06/escort-emote/`. No actual Retail render or new Modern run is claimed. [Escort contract](../../specs/escort-quests.md).

## Sources

- User-supplied clean-room M2-MAT section (approved2026-10-17), `/home/osso/.worktrees/logs/m2-p5-s1-mat-source-assistance-2026-10-17.md`, SHA256 `b16ad486bd0e706d2369679f91ef24569959e7b5709ca4d29503701482edb204`. W/C labels are provenance only; no underlying source accessed.

- User-supplied clean-room A6/A7 spec (2026-10-15), `/home/osso/.worktrees/logs/anim-cleanroom-spec-2026-10-15.md`; provenance labels were not opened or searched.
- `godot/core/src/m2_inheritance.rs`, `godot/rust/src/animation/billboard.rs` — authored parent composition and behavioral fixtures.

- AGENTS.md — Animation section, blend_time rules, ANIM_* location
- `src/rendering/model/animation/bevy_curves.rs` and `bevy_player.rs` — runtime implementation and deferred teardown
- `data/diagnostics/event-driven-updates-20260907/bevy-animation/native-offline/explicit-m2debug/` — native model motion evidence
- `../../data/diagnostics/npc-motion-20260909/{npc-animation-green,npc-lod-green,npc-existing-lod-green,landing-run-green-final}.txt` — current focused NPC idle/LOD and landing proof
- `/tmp/claude/movement-animation-{red,green}-4e896a2.out` and `/tmp/claude/native-animation-authored-id-{red,green}.log` — shared selector and authored-ID unit evidence
- `/tmp/claude/native-locomotion-input-red-2df84899.log` — real-input fixture boundary before local selector wiring
- [character-generation.md](../character-generation.md) — glTF animation pipeline, template skeletons, crossfade table

## See Also

- [[character-rendering]] — HD skeleton loading, bone remapping, jaw bone hack
- [[rendering-pipeline]] — M2 mesh assembly that animation drives
- [[networking]] — separate transport clock versus windowed animation stage
- [[npc-motion-validation]] — bounded native idle, landing, and terrain evidence
- [[spell-visuals]] — spell kit animations, models and missiles over this action layer
