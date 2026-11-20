# Networking

The game-engine connects to game-server over UDP using Lightyear 0.28 (netcode). The server runs at 20Hz; the client receives replicated entity components (`Position`, `Health`, `Mana`, etc.) and sends `PlayerInput` messages.

## Architecture

```
game-engine (client)              game-server (headless Bevy)
  lightyear client plugin    ←→   lightyear server, UDP :5000
  shared crate components         shared crate components
  Remote entity detection        Player spawn on connect
  PlayerInput → server            Apply movement, creature spawning
```

The `game-server/crates/shared/` crate is depended on by both sides. It defines replicated components and protocol channels:
- `MovementChannel` — unreliable, for position updates
- `CombatChannel` / `ChatChannel` — reliable ordered

## Initial local-player facing (2026-10-15)

Current-master native49 receives the fresh human Mage's source TDB orientation5.10444 correctly: first root yaw is0.392051 modulo2pi (wire yaw is source+pi/2), retained through60 observed frames. Entering gameplay later replaces that pose because `UnitMotion::new` initializes prediction facing toPI; `gameplay.rs` applies that state as render yaw minuspi/2 on every prediction frame, including idle. Initialize prediction facing from the same authoritative initial yaw already used by the root (`godot/rust/src/world.rs`); [`gameplay.rs`](../../../godot/rust/src/gameplay.rs) consumes it for prediction and model orientation. Later local turns and controlled/forced-facing authority are unchanged.

The real private5911 replication RED is `forever-native49-replication-matched/receipts.json`; the focused regression fails PI versus6.6752367 (`facing50-unit-red.log`). Bao and Spirit Healer first-root yaws independently match their static source spawn rows within4e-7rad (`native49-static-npc-first-rotation.json`): this is a local prediction initialization bug, not universal NPC orientation failure. No turn/movement workaround is used. Post-fix9c0927eb8 passes12 focused world controls and both-skin native Bashiok50: the idle player retains source facing and the real cast lands5yd ahead without a turn stimulus. Actual25yd owner movement leaves the source actor stationary. Original1920×1080 body PNGs were inspected; normal-ADD wall removal60501/60641ms is not timing-qualified (whole-run PSI peak2.42). [Contract](../../specs/player-movement-sync.md); [Toy consumer](toy-box.md#source-creature-opacity-2026-10-15).

## Native Godot network worker

`godot/network/src/lib.rs` runs Lightyear independently of rendering. The bound UDP socket and the FIFO host-command queue now wake the worker; 60 Hz is a maintenance deadline for pings, resends, and Netcode updates when no event arrives. Each wake uses the same receive/send pipeline and consumes no datagrams outside Lightyear. The 20 Hz Lightyear fixed timeline and wire channel registrations do not change. The Godot host still samples input and applies returned replica batches in its normal frame. See the [latency-path investigation](../investigations/world-latency-path.md) for send/receive timing and the separate authoritative movement path.

## Application network cadence and dispatch (retired Bevy client)

`NetworkTick` remains a main-world 60 Hz logical application cadence, while live Lightyear work runs in a separately clocked 60 Hz worker per connection. UDP, transport timers, replication, and typed receive continue while rendering or the main world is blocked. Main receive/apply/send dispatch plus reconnect/reset lifecycle work run only on `NetworkTick`, not every rendered update. The authoritative client/server simulation remains negotiated at 20 Hz; neither clock changes wire formats or simulation rate.

The historical main-world transport path and receiver park/restore workaround are retired. Application handlers consume owned `Inbox<M>` data; Lightyear receivers remain worker-owned.

`network_events` owns one incoming and one outgoing registry. Route registration initializes `Inbox<M>` and records a typed worker relay. A worker relay drains its transport receiver into an owned FIFO batch; main-world updates append that batch to `Inbox<M>`. Incoming routing samples each inbox once and invokes eligible handlers in registration order only when buffered work exists. Outgoing routing invokes registered handlers only when their cheap queue/dirty predicate is ready. `MessageReceivers<M>` presents one main inbox; `MessageSenders<M>` presents the worker sender only while connected. Auth, gameplay/API, profession, auction, and social handlers use these adapters. Collection/death retain their reply-owning consumers rather than competing generic handlers. Auth solely consumes character-creation responses and emits a local result event; the character-create scene observes that event only while active, avoiding a second network consumer.

### Dedicated network world implementation boundary

`a35b1c5c` through `01cfcade` add `src/network_runtime/worker.rs`, `messages.rs`, and `replication.rs`: a separately clocked 60 Hz Bevy network-world owner, typed owned-message adapters, and a server-entity-keyed replication mirror. `aa6fda57` adds `connection.rs` and starts one network world for each main-world connection. That worker exclusively owns Lightyear client/UDP transport, protocol registration, replication receiver, typed transport receivers, and the existing 50 ms (20 Hz) simulation interval. It publishes FIFO main-world closures for inbox batches, replication state, and lifecycle state; the main world owns UI/render entities and proxy `Client`, `Connected`, and `Disconnected` markers only.

`cec56837` mirrors protocol components by canonical server entity identity. Snapshots materialize main render entities with `Remote` and required components before Player/Npc observers run; despawns clear the mapping. At shared-protocol `d3b0736` and engine `6a713af1`, `CastState` joins that snapshot set: its named spell, duration, elapsed time, cast kind, and lifecycle addition/removal cross from the worker world to the render entity. This makes real replicated cast state available to overhead rendering; it does not itself draw a spellbar. Worker and render entities are not interchangeable. `52508d1d` maps `SetTarget` outbound main entities to server identities and maps inbound emote/combat visual references back to main entities; unresolved visuals are omitted while combat logs retain server IDs. `a5f6eab0` applies the same main-to-server conversion to duel, inspect, and current/default spell targets. Explicit numeric spell selectors remain server IDs. Other entity-bit boundaries must use the same explicit conversion rather than treating world-local entity bits as equivalent.

### Authoritative NPC names

Shared-protocol `c8a06c0` makes `Npc` carry `template_id` and UTF-8 `name`; it is `Clone + Eq`, not `Copy`. Server `fc46567` loads `creature_template.name`, rejects a spawn whose template is absent rather than substituting defaults, and copies that name into each spawned `Npc`. Engine `79a252be` clones `Npc` into replication snapshots, so the main-world `On<Add, Npc>` observer receives the captured name with its support components and later snapshots can replace it. The UTF-8 fixture `Loup — Écorché` covers the SQLite-to-spawn and worker-to-main snapshot boundaries. This documents data availability only: UI projection and visible nameplate rendering remain separate work.

`runtime-tests-transport.log` records 13/13 module tests, including encoded Lightyear loopback delivery while the main app remains unupdated. `owned-inbox-red-behavior.log` then `owned-inbox-green.log` record dispatcher RED and 8/8 GREEN proof. `independent-udp-handshake.log` records a real UDP handshake **1/1** after `54411453` excluded resource entities from the replication `EntityRef` query; the worker sent handshake packets without a main-app update. `worker-restart-tests.log` records **3/3**: worker join, closed old sender, stale queue cleanup, then a second UDP handshake without a main-app update. `worker-char-create-response.log` records **3/3** real transport response tests through the separate worker App and main inbox relay; `worker-auth.log` records **23/23**; `wire-identity.log` records **19/19**. `migrated-ui-reconnect-fixtures.log` records **11/11**, including the previously pending reconnect fixture. `worker-permit-lifecycle-fixture-green-retry.log` records **3/3** worker-permit lifecycle/cadence cases; active cooldown coverage is **3/3**. Native `worker-native-inworld/` reached InWorld with player/NPC mirrors and a routed Who reply (`Theron`, one result). Replicated equipment set/clear is separately proven; native ordinary disconnect/reconnect proof is recorded below.

Equipment uses owner-specific `EquipmentChanged` notifications for direct mutation, model dependency arrival, and replication confirmation. Rendering requests coalesce while work is pending; a final changed IPC batch renders once. Replicated player equipment and face changes retain the existing character rig and apply in place. Visual replacement occurs only when mount identity or race/sex changes; dismount respawns the character model before deferred customization. Authoritative snapshots clear only slots previously owned by replication, preserving unrelated local equipment. `eaeaf9ed` adds real human/helmet `EntityReplicated` regressions (RED 2/2 → GREEN 4/4). Native `bevy-animation/native-fixed/{before,head,cleared}.json` proves server-driven Head 1128 set/clear retained `humanmale_hd.m2` and restored the exact baseline appearance. This proves exported lifecycle state, not pixels or animation equivalence. `db7e6e7b` makes IPC dispatch conditional on nonempty `PendingIpcCommands`, before `dispatch_ipc_commands` acquires heavy parameters.

`dc6183f8`, `550b637a`, `9a6b6679`, `1c1d7998`, `ae222f0e`, `e9b81652`, and `fc99128b` remove these literal clean-frame application paths: reconnect/reset lifecycle, sound maintenance, active cooldown advancement, local mount/tag/alive synchronization, addon watcher polling, and the combined spellbook/UI clean cycle. UI screen sync and pointer hit-testing are change-driven; automation and addon application are request/change-driven; active spellbook cooldowns advance on `NetworkTick` only while present. Footstep attachment is relevance-driven, while ambient/music reconciliation follows input or playback removal. Rendering, remote interpolation, animation, and active UI presentation remain render-frame work. These changes have no CPU/FPS-improvement claim pending controlled measurement and user observation.

## Cast presentation boundary

Server `211d86a`/`3ba4085` adds the currently bounded authoritative cast lifecycle. Player `SpellCastIntent` and `StopSpellCast` messages now enter a server handler; available spell data is validated, a named `CastState` is attached for non-instant casts, elapsed time advances, and state is removed on stop, forbidden movement, or expiry. The handler intentionally does not apply spell effects, mutate health, or create NPC casts. Targeted server tests passed for start/progress/expiry, stop/movement cancellation, and rejected requests. The corresponding engine snapshot test is written but has no current passing engine command record; overhead spellbar rendering is separate in-progress work.

## Current proof and limits

Focused proof records historical main-thread network **8/8**, migrated API **55/55**, equipment **13 passed** plus **2 appearance-event tests**, equipment IPC FIFO **1/1**, and worker character-create transport responses **3/3**. New worker proof records worker/adapter **13/13**, owned-inbox dispatcher **8/8**, restart cleanup **3/3**, worker-permit lifecycle/cadence **3/3**, worker auth **23/23**, wire identity **19/19**, migrated UI/reconnect fixtures **11/11**, sound maintenance **39/39**, and active cooldown coverage **3/3**. `4d3c7ed6` adds actual-worker RED/GREEN proof that a forced notice preserves its policy data and requests the worker Netcode disconnect. At `1cce4171`, an authenticated native InWorld client matched the server connection; an admin kick then produced real `Disconnected`, InWorld → Login, visible `LoginRoot`, and zero network links/replicas. Hidden semantic scene entries remain, so this is not full scene cleanup or visual proof. Client `1057253` also completed an ordinary native reconnect: test-server PID `483229` restarted as PID `1060054`, the client timed out, connected with a new ID, reauthenticated, returned to InWorld, and routed `Who Theron` with one result. The test client was stopped; the server remains running. Native Head 1128 set/clear proves rig/model retention and baseline appearance restoration. `7e3a1828`/`c52a8c88` add two real-human asset proofs: an equipped helm's `GlobalTransform` follows the sampled animated joint, and a shared-skin chest vertex changes under CPU joint/inverse-bind deformation at two Stand samples. `f616f48a` proves the real CharSelect asset lifecycle: human + helm spawn and animate, root/joints/helm despawn, then respawn and animate again. Walk sampling was rejected because idle policy crossfaded it back to Stand, invalidating the fixture oracle rather than exposing a production regression. Remaining proof is native visual equivalence and controlled CPU/performance measurement; GPU deformation and pixel equivalence are not inferred from CPU-side skinning.

## Sources

- [`src/network_runtime/replication.rs`](../../../src/network_runtime/replication.rs) — engine worker/main cast snapshot bridge
- [`../../../shared-protocol/src/casting.rs`](../../../../shared-protocol/src/casting.rs) — replicated cast state
- [`../../../game-server/crates/server/src/cast_presentation.rs`](../../../../game-server/crates/server/src/cast_presentation.rs) — bounded server cast lifecycle

## See Also

- [[nameplate-design]] — cast state consumer and planned display policy
- [[godot-replication]] — the Godot client's replicon receive side without an ECS replica

## Auth Flow

Startup authentication is queued directly to the worker at connection creation (`0dd32b35`); it does not wait behind main-thread replica/model construction. `aa3b81ea` prepares senders before incoming responses, while connection callbacks remain afterward to preserve forced-notice ordering. Real local-server regressions prove authentication with main callbacks stalled, then login → selection → EnterWorld on the first main receive pass. Native `b9374d82` reached InWorld even with the main connection callback delayed about 91 seconds. Responses, token persistence, UI transitions, and ECS changes remain main-owned.

**Bounded startup proof (2026-09-09)**: before server commit `34e7551`, local `cargo rd --bin game-engine -- --no-ui --screen inworld` captured the main thread at three seconds in `insert_npc_transform` → `spawn_replicated_npc` → uncached `load_m2_cached` → `parse_bone_animations`; `apply_network_updates` precedes `run_network_ticks` in `First`, so premature NPC replication blocked the first main-world auth dispatch. `34e7551` hides existing and newly spawned `NetworkVisibility` targets for every `ClientVisibility` connection until character selection grants nearby targets. Its verifier records 25 focused tests plus formatting and check. The exact command then reached login success at app time 1.896 s and InWorld at 6.57 s within the ten-second limit (`data/diagnostics/northshire-appearance-placement/{proof-ledger.md,post-visibility-run.txt}`). A standalone screenshot CLI attempt lacked `LD_LIBRARY_PATH`; this is startup proof, not visual proof for the original NPC appearance or cart defects. The historical 18-second delay was a different invocation.

1. **Register**: client sends `RegisterRequest { username, password }`. Server hashes with argon2, stores in redb `PASSWORDS` table, returns session token.
2. **Login (password)**: client sends `LoginRequest { token: None, username, password }`. Server verifies argon2 hash, returns token.
3. **Login (cached token)**: client sends `LoginRequest { token: Some(cached), username, password: "" }`. Server validates token directly.

See [authentication storage](../../authentication.md#storage) for server-keyed engine token paths and the separate headless CLI cache.

The client uses Lightyear 0.28's `Remote` receive marker; `Replicated` is only the deprecated compatibility alias.

**Security note**: passwords are transmitted in plaintext over UDP — netcode has no encryption. Acceptable for LAN/dev only.

## Local Player Speed and Stop Input

The Godot client predicts its own player and reports each position in `PlayerInput`; game-server adopts it only within speed × a 0.5 s movement bank, at most 0.25 s per input. A client faster than the server's speed drifts ahead once the bank is spent: before `888ea4ca` it swam at run speed (7 yd/s, 20.9 yd in 178 frames live) while the server capped it at `SWIM_SPEED` 4.72, and it ignored snares.

- **Speed.** `PlayerMovement` mirrors the server's `compute_movement_speed`: swim/run/walk base × direction multiplier (backpedal 0.6, strafe 0.8) × an aura multiplier. The server sends no aura multiplier; its replicated `MovementSpeed` is base × aura × direction for the newest input it applied, written only when it applies one. The client divides a newly replicated value by the unmodified speed of its newest reported input. The value is read only on change, so a later input of another direction does not re-derive it. After a direction change in flight the ratio is wrong for about one round trip, then the next replicated value corrects it; the bank absorbs the overshoot.
- **Stop.** The first idle frame after movement or a jump sends one `PlayerInput` with no direction and the final position; a game menu that halts movement sends it through `stop_input`. The server then recomputes speed with direction multiplier 1, so a backpedal release is visible as `MovementSpeed` going from 0.6× back to 1×.
- Gap: an aura gained while standing still is only replicated after the next applied input. See [player movement sync](../../specs/player-movement-sync.md).

## Entity Replication

On `Added<Position>` with Lightyear's `Remote` marker:
- Own player entity: attach camera follow
- Other entities: spawn placeholder mesh or M2 model

NPC display resolution: `Npc { template_id }` → `ModelDisplay { display_id }` → FDID → M2 file.

## Empty-Stage Replication NOOPs

The empty InWorld diagnostic stage suppresses visuals, not networking. A preserved run reported `remote_entities=133` with one local player; the scene contained 132 NPCs plus that local player, so the count includes the local player despite its name.

Before `538e8329`, `interpolate_remote_entities` performed remote visual `Transform` interpolation every rendered `Update` frame, including hidden NPCs in pre-`Npcs` stages. `538e8329` moves that system behind the cumulative `Npcs` stage gate. `Empty`, `Character`, `Skybox`, and `Terrain` now leave remote visual `Transform` unchanged while connection/auth, replication receive, and `sync_replicated_transforms` remain active; replicated network positions and rotations still update `InterpolationTarget`/`RotationTarget` for later visual stages. NPC policy evaluation remains a separate visibility boundary.

Lightyear equality-suppresses the final client ECS replacement for equal replicated components, but server-side same-value `Rotation`/`MovementSpeed` input writes and grounded gravity state still entered change detection, serialization, and transmission. Actual wander movement remains real `Position` change, not a replication NOOP. The current nearby movement-type-2 NPCs have no waypoint rows, so waypoint-delay behavior is not implicated in this workload.

`e745d35e` removes the steady-state NPC visibility scan. `Changed<Npc>` applies policy to only the added or changed entity. `sync_local_alive_state` writes `LocalAliveState` only when its boolean changes; that transition triggers a one-time scan that reapplies only `DeadOnly` policies. Dawn/dusk phase transitions trigger a one-time scan that reapplies only scheduled policies. Game-state or NPC-stage activation performs one full reconciliation. No full replicated-NPC visibility query runs between those triggers. History: `1a1a8179` introduced per-frame reconciliation, `6ffa6ce0` retained it for day/night policies, and `3c77d346` only guarded equal writes.

Conditional client writes and server state updates are committed in `3c77d346`, `e745d35e`, `2927382`, and `ae81c65`, with regression tests for stable and changing state. The focused `e745d35e` GREEN run passes 7 event-driven visibility tests; no CPU improvement is claimed. The post-gate live replacement used game-engine commit `538e83290769c70a6980ec0903db74bf2981c0fb`, PID `2960624`, start ticks `182917558`, and socket `/tmp/game-engine-2960624.sock`; its pre-gate comparison used commit `96e1308a31940ed5c03046b574ca0b52fe15d8e2`, PID `2592665`, start ticks `182782909`, and socket `/tmp/game-engine-2592665.sock`. Both had no world camera; remote counts were `133` and `134`. Aggregate CPU changed `325.49% → 288.12%`, compute-pool CPU `229.17% → 197.62%`, and client gfx occupancy `6.93% → 5.60%`. FPS/frame direction is not acceptance evidence because runqueue delay and live conditions drifted. The subsequent strict-Empty eu-stack capture contains no interpolation stack, but about `2.9` cores remain, so the root-cause loop continues. See [[replicated-unit-noops]].

## Network World Reset Scheduling

Commit `ce0ce2d0` (`Gate network reset flush until due`) keeps the exclusive `flush_pending_network_world_reset` system out of frames with no pending reset or a target frame that has not arrived. `network_world_reset_is_due` compares `NetworkUpdateFrame` with the pending target; once due, the existing flush preserves the earliest target, one-frame deferral, exactly-once reset, and all existing reset content.

The pre-fix final Empty PID `2390217` profile sampled the exclusive flush wrapper at **16.12%**. That interval may include a real one-time startup reset, so it was attribution evidence only. RED/GREEN evidence is `/tmp/claude/game-engine-perf/network-reset-due-gate-red.log` and `network-reset-due-gate-green.log`; formatting is `network-reset-due-gate-cargo-fmt.log`; Rust-readability artifacts are under `network-reset-due-gate-readability/`.

Post-fix PID `2402583` remained focused, `InWorld`, and connected with one link/player; it retained FPS text and zero terrain, `Camera3d`, or displayed NPCs. The steady profile contained neither `flush_pending_network_world_reset` nor `network_world_reset_is_due`. However, twelve passive windows after the same 30-second warm-up measured **12.05% mean**, **11.75% median**, and **14.00% maximum** CPU; **0/12** met `<=10.0%`. The due gate is behaviorally verified but did not improve the Empty CPU result. Character remains blocked.

## Initial Reconnect Disconnect Marker

Lightyear `NetcodeClient` requires an initial `Disconnected { reason: None }` marker. Before `0d215316`, the client observer misclassified that marker as a real loss while `GameState::InWorld` and `ReconnectPhase::PendingConnect`; it queued another network reset and replaced the client entity and client ID about every 100 ms before the netcode handshake. This was the source of the reconnect storm, not auth/token rejection.

Commit `0d215316` ignores only a reasonless initial marker with no forced-disconnect notice during `PendingConnect`. Reasoned pending failures, connected disconnects, forced disconnects, and existing authentication/token, character-selection, world-reset, and retry behavior remain handled. RED evidence is `/tmp/claude/game-engine/reconnect-initial-marker-red.log`; GREEN evidence is `/tmp/claude/game-engine/reconnect-initial-marker-green.log` (**14 passed**); formatting is `/tmp/claude/game-engine/reconnect-initial-marker-fmt.log`; readability artifacts are `/tmp/claude/game-engine/reconnect-initial-marker-readability.json` and `/tmp/claude/game-engine/reconnect-initial-marker-readability-metrics/`.

Post-build proof is `/tmp/claude/game-engine/reconnect-fixed-runtime.json` and `/tmp/claude/game-engine/reconnect-fixed-live-current.log`, recorded at engine docs commit `6b034959` with server HEAD `4aca4d3`. The old client PID `2846177` (SHA `84f6ecc...`) was terminated before launching the fixed binary. Exactly one strict-Empty client remained: PID `3715288`, start ticks `192167263`, SHA `aef6f08d318a21063d698816b8202ed21f6ca70b7cf4d015a2520a5f107619c3`, current socket `/tmp/game-engine-3715288.sock`. Across the ten-second stability check, PID/start identity and client ID stayed unchanged; `InWorld`, `connected=true`, `connected_links=1`, `local_players=1`, ping remained `pong`, and performance was **10.21 FPS / 97.98 ms**, `focused=false`. Scene output had 78 NPC entries, all undisplayed, with zero camera/terrain/WMO/doodad/particle terms; terrain tiles/cache counts were zero. Startup showed one expected initial Connecting marker, one Netcode connect/login/InWorld path, and zero InWorld disconnects, reconnect loop, panic, OOM, or device-loss messages. Server PID `3123827` remained cargo-watch managed, matched its target SHA, and admin ping was `pong`. This proves stable rebuilt runtime health without another server restart; the real reconnect ordering remains covered by the App-level RED/GREEN test.

## Demand-Driven IPC Status Snapshots

Commit `abf68fd9` moves the eight expensive status snapshots out of unconditional InWorld `Update` work. IPC now orders `Receive → RefreshStatus → Dispatch`; queued commands select only their required network, terrain, sound, character, gear, appearance, roster, or map refresh. Idle updates with no IPC command perform no status-snapshot rebuild, and `Ping`/`Performance` request none. The duplicate map-sync registration in `game/networking/mod.rs` was removed. See [[procedural-cloud-regeneration]] for the exact dependency matrix and RED/GREEN evidence. The rebuilt status-demand client still consumed 369.05% of one core; without a matched pre-change workload this establishes no isolated status-refresh CPU effect and did not satisfy the Empty gate.

## Strict Empty Pacing

`281d291a` removes the former forced 100 ms / 10 FPS Empty limiter. Only the configured global frame-rate limit now applies; disabling it leaves Empty uncapped. Prior near-10-FPS Empty readings are historical capped data, not CPU-baseline or CPU-savings evidence. Canonical retirement and pending uncapped Green status: [[procedural-cloud-regeneration#strict-empty-pacing-retirement]].

## Who Query Runtime

`WhoPlugin` keeps query and response handling active across stages because IPC Who requests need immediate unavailable replies, while Lightyear inbound messages must be consumed before its `Last`-schedule receiver clear. Commit `2c265ffa` (`Avoid dirtying idle Who runtime`) fixes the idle sender path: `send_pending_queries` previously called `pop_front()` on an empty queue every `Update`, which advanced `WhoRuntimeState` change ticks. A read-only empty guard now skips the destructive loop while preserving FIFO sends, unavailable replies, inbound updates, reset cleanup, and later-stage behavior.

The behavioral RED/GREEN evidence is `/tmp/claude/game-engine-perf/who-idle-change-tick-red.log` and `/tmp/claude/game-engine-perf/who-idle-change-tick-green.log`. `cargo fmt` passed, and Rust-readability evidence is under `/tmp/claude/game-engine-perf/who-idle-change-tick-readability/`. This is a semantic idle-state correction, not a measured CPU-savings or Character-readiness claim.

## Multi-ADT Terrain Streaming (Planned Phase 3)

Server sends `LoadTerrain { tile_x, tile_y }` messages as player moves. Client `TerrainManager` tracks loaded tiles in a `HashMap<(u8,u8), Entity>` and despawns out-of-range tiles.

## Known Issues

**Remote login panic (2026-03-06)**: after netcode connection is established, lightyear server panics in `src/send/components.rs:1130` ("not yet implemented") on a `ReplicationMode::SingleSender` path. The server restarts under systemd and the client times out. This is a server-side replication bug, not a firewall issue — UDP traffic was confirmed to flow both ways. Fix: add diagnostics around `Replicate` insertion and `ReplicationSender` component on connect. See [remote-login-debug-2026-03-06.md](../remote-login-debug-2026-03-06.md).

## Sources

- [network-integration.md](../../network-integration.md) — phased integration plan, crate deps, phase deliverables
- [remote-login-debug-2026-03-06.md](../../remote-login-debug-2026-03-06.md) — remote login failure, lightyear replication panic
- [authentication.md](../../authentication.md) — auth flow, token storage, argon2, redb tables
- [replicated-unit-noops](../investigations/replicated-unit-noops.md) — empty-stage NOOP evidence and suppression commits
- [application network tick source](../../../src/network_tick.rs) — `First` ordering: drain worker updates before logical network ticks
- `../../../data/diagnostics/northshire-appearance-placement/startup-stacks.txt` — September 9, 2026 three-second local InWorld main-thread capture
- [application network dispatcher](../../../src/network_events.rs) — typed owned inbox/outbox registration and worker relays
- [network runtime foundations](../../../src/network_runtime/mod.rs) — worker, adapters, replication mirror, and per-connection lifecycle bridge
- [client networking source](../../../src/game/networking/mod.rs) — starts the worker connection and retains main-world interpolation/application lifecycle
- [equipment source](../../../src/game/equipment/equipment.rs) — owner-specific render invalidation and coalescing
- [character-create source](../../../src/scenes/char_create/mod.rs) — local creation-result UI observer
- [event-driven application updates](../../specs/event-driven-application-updates.md) — behavior contract and focused proof
- [client disconnect handling](../../../src/game/networking/disconnect.rs) — initial disconnect-marker filtering and reconnect/reset behavior
- `game-engine` commit `0d215316` — ignore initial reconnect disconnect marker
- `/tmp/claude/game-engine/reconnect-fixed-runtime.json` and `reconnect-fixed-live-current.log` — fixed rebuilt-client stability, scene, IPC, and server identity proof
- [client NPC networking source](../../../src/game/networking/npc.rs) — event-driven visibility policy systems
- [replication snapshot source](../../../src/network_runtime/replication.rs) — cloned `Npc` snapshots reach main-world add observers
- [shared `Npc` component](../../../../shared-protocol/src/components.rs) — replicated template ID and authoritative UTF-8 name
- [server NPC spawn source](../../../../game-server/crates/server/src/zones.rs) — copies loaded template name into spawned NPCs
- [client player networking source](../../../src/game/networking/player.rs) — semantic alive-state updates
- [client Who runtime source](../../../src/who.rs) — Who query/send/receive/reset behavior
- [server networking source](../../../../game-server/crates/server/src/networking.rs) — entry-time nearby visibility grant
- [server interest source](../../../../game-server/crates/server/src/interest.rs) — pre-entry target hiding for `ClientVisibility`
- `game-server` commit `34e7551` — real UDP pre-entry/auth/nearby/movement regression
- `game-engine` commit `e745d35e` — event-driven NPC visibility
- `/tmp/claude/game-engine-perf/pre-ui-empty-508891a6-live.json` — connected empty-stage relaunch proof

## See Also

- [[ui-system]] — login UI that feeds into the auth flow
- [[terrain]] — terrain streaming (Phase 3 networking dependency)
- [[lore-knowledge-graph]] — server-side graph authority model
- [[replicated-unit-noops]] — empty-stage semantic no-op boundaries and suppression fixes
- [[inworld-disconnect-reconnect]] — Windows in-world disconnect feedback, UDP timeout and recovery proof
