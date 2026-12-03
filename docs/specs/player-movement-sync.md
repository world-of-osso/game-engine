# Player Movement Sync

The Godot client predicts the local player's movement and reports each moved position to the server in `PlayerInput`; the server (game-server `networking_movement.rs`) adopts that position only as far as its speed × movement bank allows. The client must predict at the speed the server grants and report the stop, or client and server positions drift apart. Source: `godot/rust/src/gameplay.rs` (`PlayerMovement`). How it works: [networking](../wiki/systems/networking.md#local-player-speed-and-stop-input).

## What it must do

### Initial facing
- Prediction starts from the first replicated player Rotation yaw, not a fixed PI default. Entering idle gameplay must not replace the authoritative spawn facing before any player turn/move input.
- Later ordinary rotation snapshots do not overwrite local turns; existing controlled and forced-facing updates retain their authority.
- Native first-root and post-gameplay poses are separate observations; correct NPC replication does not certify local-player prediction.

### Speed
- [x] Predicted speed = the server's `compute_movement_speed` without auras: swim (`SWIM_SPEED`, while swimming), run or walk base × direction multiplier (backpedal 0.6, strafe 0.8), × the aura multiplier.
- [x] The aura multiplier is the local player's replicated `MovementSpeed` over the unmodified speed of the newest reported input, re-derived only when the replicated value changes (the server rewrites it only when it applies an input). 3.5 after a forward run input is a 50% snare: run 3.5, backpedal 2.1, strafe 2.8, walk 1.25, swim 2.36.
- [x] A replicated 0 (root) predicts no movement.
- [x] Live: in deep water the client swims at 4.72 yd/s (7.0 before) and the server ends where the client does (`godot/tests/world_speed_walk.gd`, `SPEED_SWIM=1`, `--fixed-fps 60`).
- [ ] Live: under a snare or speed aura the server's position stays with the client's.

### Server teleports
- [ ] On a new server movement epoch, suspend local movement and gravity at the authoritative destination until the destination terrain and known nearby WMO collision are resident. Request the destination tile even on a same-map teleport. Clear velocity from the previous position.
- [ ] If collision is not resident after 60 seconds, log an error and resume. A loaded but unsupported destination is not treated as unloaded.
- [ ] A long same-map teleport with real terrain holds the player at the destination while loading and resumes movement once collision is resident.

### Forced-forward aura

- The local player's replicated `UnitFlags2::FORCE_MOVEMENT` (0x40, aura241) forces forward input exactly1 even while idle or holding backward. Strafe remains independent; both mouse buttons cannot add another forward contribution.
- Clearing the flag restores ordinary input. Forced movement must not enable persistent autorun or replace scripted-forward behavior.
- This generic input contract does not establish individual toy mount/body availability, rendered pixels or fresh wire acceptance.

### Steps, falls, and touchdown
- A grounded player may step down at most `STEP_DOWN_HEIGHT` (0.6 yd, a client limit based on the normal downward cap in [WoWee](../wowee-collision.md#ground-resolution-priority)). Grounded player support and step clearance use the default 1.0 yd `shared::ground::PLAYER_STEP_UP_HEIGHT`; a taller obstacle blocks walking. VERIFIED Retail 12.1.5 build 70688 ground-step getter `[0x1419fb300,0x1419fb342)` reads float32 1.0 (`0000803f`), with conditional character scaling and active-step rise subtraction (local `wow-retail-decompile/work/specs-70688/R-swim-exit.md` and `work/review-R-swim-exit/REVIEW.md`). The client and server use the same default, independent from `FLOOR_SEARCH_UP_HEIGHT` (1.6 yd) for general floor queries and navmesh climb. The 0.3 yd `shared::movement::GROUND_SNAP_THRESHOLD` is the grounded contact tolerance.
- Beyond the step-down limit, losing support starts a fall from rest. It sets `PlayerMotion::FALLING` (`MOVEMENTFLAG_FALLING`, TrinityCore `ea5113cce9d3` `MovementInfo.h:43`), not `JUMP_STARTED`. A jump pressed on the step that leaves support launches from that support, not from the floor below. The client reports falling height even after horizontal input stops.
- Client prediction and server height validation use `shared::movement::JUMP_IMPULSE` (7.955547 yd/s upward, 2018 Retail `CMSG_MOVE_JUMP` packet, https://www.noob-club.ru/index.php?topic=58503.90) and `GRAVITY` (19.291103 yd/s², TrinityCore `ea5113cce9d3` `MovementTypedefs.h:81`). Touchdown is at the floor, not within the grounded snap tolerance. Fall damage remains server-owned and starts at a raw drop of 14.57 yd before Safe Fall (`ea5113cce9d3` `Player.cpp:27444–27477`). The TrinityCore pin does not establish Retail's step-down distance.
- A flat jump at 60 Hz reaches contact in approximately 0.82 s. JumpStart plays its authored duration and leads into Jump only if still airborne. At contact, JumpEnd or forward-running JumpLandRun starts immediately, even if JumpStart is unfinished. Crossfades retain the 150 ms minimum.

### NPC vehicle driver
- A controlling seat's replicated `VehicleDriverMovement` selects the NPC named by `VehiclePassenger.driver` as the input/prediction mover; the seated player's body remains server-controlled.
- Driver reports use the rider's adopted movement epoch and the NPC's logical position/facing. No seat-height body position is reported as the vehicle position.
- Source NPC walk/run speeds, Vehicle Flags and TurnSpeed govern gait, no-strafe/no-jump/fixed-position constraints and turn rate. NPC visuals retain their existing M2 alignment.
- Non-controlling passengers remain held. Exit/removal restores ordinary body input; existing teleport, modal-stop and mount-owner behavior stay unchanged.
- Server-channel, native input, synthetic attachments and actual-model/both-skin pixels require separate proof.

### Stop input
- [x] The first idle frame after a moving or jumping input sends exactly one `PlayerInput` with no direction, no jump, the final predicted position and the adopted epoch; later idle frames in that epoch send nothing.
- [x] Adopting a new teleport epoch reports current movement intent once even while stationary; a stop reported under the previous epoch cannot establish the new epoch's stopped state.
- [x] A game menu that halts movement sends that one stop too, without resending airborne state.
- [x] Every release in the native input fixture (walk, run, backpedal, strafe, swim, jump landing, menu return) sends exactly one stop.
- [x] Live: after a backpedal release the server replicates the unmodified speed (only a stop input makes it recompute; 2.833 stayed before) and its position matches the client's.

### Player strafe presentation
- [x] An ordinary player strafing on land plays the forward Walk (4) or Run (5) clip, not Shuffle (11/12). Backward input, with or without strafe, plays WalkBackwards (13) at the client's ordinary backpedal gait.
- [x] A side-only strafe aims the visual 90° to its side; a forward diagonal aims it 45° to its side; a backward diagonal aims it 45° to the opposite side, so the backward clip steps along the diagonal. Swimming instead keeps the logical facing and plays SwimLeft/Right for lateral or forward-plus-lateral input and SwimBackwards if backward is active.
- [x] The model turns gradually from its current pose. An unchanged clip continues playing as the direction changes; clip transitions retain the 150 ms minimum and outgoing-pose continuity.
- [x] Prediction, reported position and yaw, camera, and server speed classes are unchanged. Both axes of a diagonal reach the server via the existing `PlayerInput.direction`; the other client applies the same visual rule to the replicated movement bits.

### Remote airborne locomotion
- [x] Replicated FALLING without JUMP_STARTED selects Fall 40, then returns directly to movement on touchdown.
- [x] FALLING with JUMP_STARTED selects JumpStart 37 whether or not there is horizontal input. Jump 38 loops if the player is still airborne when JumpStart completes; touchdown before that boundary goes directly from 37 to the landing. Stationary landings play JumpEnd 39; a forward run can play authored JumpLandRun 187. Both return to ground movement.
- [x] Airborne transitions retain the 150 ms blend floor and the currently blended outgoing pose when interrupted.

### Slow client
- [x] A client sending fewer inputs than the server's movement bank needs (one per 0.67 s frame) ends, after its stop, where the server's player stands: the server keeps moving the player to a report its bank has not reached (game-server `MovementClocks.unreached`). Live 2026-10-02, private server, `SPEED_REAL_TIME=1 SPEED_FRAME_MS=667 SPEED_RUN_SECONDS=10`: before, server 15.75 yd of the client's 66.24 (gap 50.49); after, 69.57 of 69.57 (gap 0.000; up to 10.2 yd behind while running). Evidence `data/diagnostics/posdrift-2026-10-02/`.

## How it works

- [networking](../wiki/systems/networking.md#local-player-speed-and-stop-input)
- [Retail strafe animation and model yaw](../wiki/systems/animation.md#retail-strafe-animation-and-model-yaw)
- [Remote jump clip timing](../wiki/systems/animation.md#remote-jump-clip-timing)
- game-server `docs/wiki/systems/networking.md` "Client → Server Inputs": the movement bank

## Implementation inventory

- `godot/core/src/player_physics_data.rs` — grounded step-down admission and vertical integration.
- `godot/core/src/movement_animation_data.rs` — shared player clip, model yaw target, and angular chase; `movement_input_data.rs` retains both axes.
- `godot/rust/src/world.rs` — replicated motion adapter and player-visual yaw; the unit root remains the logical facing.
- `godot/rust/src/gameplay.rs` — `PlayerMovement` jump and fall prediction, speed, aura multiplier, `network_input` / `stop_input`; `GameClient::send_player_input`
- `godot/rust/src/gameplay.rs` — the local player's replicated `MovementSpeed` from the host `Replica`
- `godot/rust/src/lib.rs` — `account_state` `local_server_speed`, `local_player_swimming`

## Tests asserting this spec

- `godot/rust/src/ground.rs`: gravity trajectories off 2 yd and 1.35 yd ledges, 0.45 yd stair descent, and a jump on the exact frame that leaves the upper support. `godot/core/tests/player_physics_data.rs`: step-down boundary and airborne contact.
- `godot/core/tests/movement_animation_data.rs` checks the land/swim flag matrix and the turn's per-frame trajectory. `godot/tests/remote_player_motion.gd` checks both the local and observer model over private UDP, including diagonals, no root-yaw change, and return to neutral.
- `godot/rust/src/animation/remote_player_tests.rs`: replicated ledge walk-off, mid-crossfade touchdown, the authored JumpStart completion boundary on HumanMale HD, and directional/swim selection. `godot/tests/remote_player_motion.gd` checks short idle 37→39 and airtime that allows stationary 37→38→39 and running 37→38→187 with their respective rigs. `godot/network/src/wire_tests.rs`: `native_bridge_receives_remote_player_motion_changes` transports jump origin, unjumped fall and stop over UDP.

- `godot/rust/src/gameplay.rs` tests: `replicated_snare_scales_run_walk_backward_strafe_and_swim_speeds`, `swimming_predicts_at_swim_speed`, `replicated_speed_is_read_against_the_newest_reported_input`, `replicated_root_stops_prediction`, `snared_run_predicts_the_server_distance`, `release_sends_exactly_one_stop_input_with_final_position_and_epoch`, `stationary_input_reports_again_after_teleport_epoch_changes`, `stop_input_reports_a_modal_stop_once`
- `godot/network/src/lib.rs` `unit_snapshot_owns_server_identity_and_component_values`
- `godot/network/examples/native_input_fixture.rs` (`inworld`, `swimming`, `menu`)
- `godot/tests/world_speed_walk.gd` (live dev or private server; `SPEED_FRAME_MS` for a slow client)
- game-server `networking_tests/receiver_rate.rs` `a_low_fps_client_run_ends_where_the_client_stopped`

## Known gaps (current cycle)

- [ ] No solo way to put a speed aura on a live player: `UseItem` casts no item spell, creatures cast no SmartAI spells, no admin aura command; Fast Footwork (level-10 talent) and a duel Hamstring need a talent commit or a second casting client the Godot client lacks.
- [ ] An aura gained while standing still reaches the client only after the next applied input (the server does not rewrite `MovementSpeed` on aura change), so the first ~RTT of movement runs unmodified; the movement bank absorbs it.

- [ ] `InputChannel` is `UnorderedUnreliable`: the one stop input (like any input) can be lost or overtaken by an older input; nothing resends it.
- [ ] With real frame deltas (`SPEED_REAL_TIME=1`) the dev server, simulating at ~0.5x wall time under load (200 ticks per ~20 s), caps even the fixed client: final gap 0.34-1.28 yd (6.67 before the fix).

## Out of scope

- Mount speed: the server writes `MovementSpeed` on mount but its next input recompute ignores `Mounted`; a server issue.
