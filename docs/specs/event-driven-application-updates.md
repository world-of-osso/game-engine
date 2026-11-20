# Event-driven application updates

> Root `src/` paths below name files deleted with the [retired Bevy client](godot-conversion.md#retired-bevy-client-user-decision-2026-10-02).

Application work is driven by a fixed network schedule, queued commands/messages, dirty data, and active simulation instead of registering every handler as frame work. Bevy rendering remains a separate concern; the small application-driver target is not a five-system limit on the renderer.

## What it must do

### Native Godot networking

- [x] The network worker handles socket ingress and host commands without waiting for the next periodic network update. Its existing 60 Hz maintenance deadline, 20 Hz Lightyear timeline, FIFO command delivery, and main-thread render/application boundaries remain in place.
- [x] The RTT footer continues to show Lightyear's real smoothed game-link measurement. No constant offset or frame/tick subtraction is applied by the UI.

### Retired Bevy client networking

- [x] Make the dedicated worker the sole 60 Hz network clock; publish one FIFO main-world application permit after each worker update.
- [x] Run Lightyear link/transport/message maintenance in a dedicated 60 Hz worker so it retains real elapsed-time behavior independently of main-world/render updates.
- [x] Add one incoming dispatcher over application-owned typed inboxes; only handlers with pending messages and satisfied eligibility run.
- [x] Preserve dispatcher registration order, per-inbox FIFO, and once-only invocation when multiple routes are ready.
- [x] Add one outgoing dispatcher; registered send work runs only when its queue or dirty-state predicate is ready. Application handlers use worker-backed typed sender/receiver adapters; the main lifecycle starts one dedicated worker per connection.
- [x] Prove native login, routed Who/friends replies, forced disconnect to Login, and ordinary transport-loss reconnect to InWorld. This samples lifecycle behavior; it is not exhaustive reply coverage.

### Equipment and other application work

- [x] Reconcile equipment for affected entities on actual equipment mutation, replicated appearance change, or required model-data arrival/replacement—not by scanning all equipment every frame. Gear/face-only replicated changes retain the existing character rig; mount or race/sex changes replace it. Native Head 1128 set/clear proves rig/model retention and restoration of baseline appearance data.
- [x] Coalesce a batch of equipment commands to its final rendered state while retaining command/result ordering.
- [x] Give collection/death replies and character-creation responses one consuming handler; notify the character-create UI locally after auth consumes its response.
- [x] Skip IPC dispatch before resolving heavy parameters when no command is pending; retain receive → requested status refresh → dispatch ordering.
- [x] Move confirmed idle application work to queued, change-driven, relevance-driven, or 60 Hz logical-tick execution; retain rendering, interpolation, and active presentation where needed.

### Startup authentication

- Queue login/registration when the network worker is created. Transport readiness controls wire delivery; main-thread replica/model construction must not delay the initial authentication request.
- Keep login responses, UI transitions, and world mutation on the main thread. Do not duplicate authentication when its connected marker is later applied.
- Prepare sender readiness from worker connection events before dispatching incoming replies, so immediate follow-up requests are not dropped. Apply connection callbacks afterward so forced-disconnect notices remain available to disconnect policy.

### M2 animation runtime

- [x] Use Bevy `AnimationPlayer`, `AnimationGraph`, and animation targets for M2 bone pose evaluation and blending; the old per-model pose application loop is removed.
- [x] Adapt currently supported M2 translation/rotation/scale semantics through Bevy curves: coordinate conversion, defaults, raw-TRS crossfading, then pivot correction.
- [x] Unchanged evaluated bone poses must not emit transform-change notifications or unnecessarily invalidate transform propagation; changed poses must still notify downstream systems.
- [x] Settled camera poses must not emit false transform changes; camera motion and collision recovery must still update normally.
- [x] Unchanged M2 effect UV offsets must not emit material modifications. Animated UV changes, track-removal resets, disabled updates, and native asset readiness must remain intact.
- [x] Preserve WoW sequence selection, continuous interrupted crossfades, debug time overrides, attachment joint identity, billboards, skinning, and offline/login/debug scene playback. An interrupted blend starts from the last evaluated raw pose without an instantaneous position, rotation, or scale change; repeated interruptions remain continuous. Ordinary crossfades retain advancing source sequence time.
- [x] Prove single-clip and crossfade poses through real Bevy playback. Parsed but unsupported M2 interpolation/global-sequence features remain explicitly unsupported, not silently changed.

## How it works

- [Native Godot network worker](../wiki/systems/networking.md#native-godot-network-worker).
- [CPU investigation](../wiki/investigations/empty-window-baseline.md).
- The dedicated worker is the sole 60 Hz network clock. After each worker update it publishes one FIFO main-world `NetworkTick` permit; `First` drains worker updates before consuming permits. Live Lightyear transport continues when the main world is blocked.
- `a35b1c5c` through `01cfcade` add the separately clocked 60 Hz worker, worker-backed `MessageSenders`/`MessageReceivers`, and application-owned `Inbox<M>` FIFO dispatch. `aa6fda57` moves live Lightyear client, UDP transport, protocol registration, replication receiver, and typed receiver relays into one worker world per connection. The old main-world receiver park/restore path is removed.
- `cec56837` and `aa6fda57` bridge replicated snapshots, despawns, and server-entity-to-render-entity identity into the main world. Main-world `Client`, `Connected`, and `Disconnected` markers are lifecycle proxies; they do not own Lightyear transport state. `52508d1d` maps target/emote/combat entity fields at the worker/main boundary; `a5f6eab0` maps duel, inspect, and current/default spell targets. Explicit numeric spell selectors remain server IDs.
- The worker runs its app at 60 Hz and retains Lightyear's **20 Hz** simulation interval. Main-world receive, apply, send, reconnect, reset, and active spellbook cooldown work run once per worker-published permit in `NetworkTick`; no wire format or negotiated simulation behavior changes.
- A UDP/replication bridge run exposed Bevy B0002 from an `EntityRef` resource query; `54411453` excludes resources. `independent-udp-handshake.log` records **1/1** real UDP handshake proof without a main-app update; `worker-restart-tests.log` records **3/3** shutdown cleanup and second-worker handshake cases. `worker-char-create-response.log`, `worker-auth.log`, `wire-identity.log`, and `migrated-ui-reconnect-fixtures.log` record scoped **3/3**, **23/23**, **19/19**, and **11/11** results. Native clients reached InWorld with player/NPC mirrors, routed Who replies, forced-disconnect Login, and ordinary reconnect; this is behavior proof, not pixel or performance proof.
- `1aec1091` added the initial tick driver and routed auth handlers. `fc82c5b7`, `0cf03d06`, `8969c18c`, `50b2df4e`, and `e56ce620` migrated application API handlers. `db7e6e7b` gates idle IPC dispatch before system parameter acquisition.

## Implementation inventory

- `godot/network/src/lib.rs`: native worker, UDP/command waits, periodic maintenance, and game-link RTT transfer to the Godot host.
- `src/network_tick.rs`: main-world permit consumer. It does not measure render time or own live transport; it drains worker updates, then consumes worker-published permits.
- `src/network_events.rs`: registered handlers plus centralized application-owned `Inbox<M>`/outbox dispatch and worker-relay registration.
- `src/network_runtime/worker.rs`, `messages.rs`, `replication.rs`, `connection.rs`: dedicated worker, typed queues, replication mirror, and per-connection lifecycle bridge.
- `src/game/networking/mod.rs`: starts the worker connection; main reconnect/reset lifecycle work runs at `NetworkTick` cadence. Remote interpolation remains render-frame-driven.
- `src/game/equipment/equipment.rs`, `src/game/networking/player.rs`, `src/status_sync.rs`: equipment and local-player work use mutation/component-change boundaries. Player appearance retains its rig for gear, face, and same-mount changes; only mount or race/sex changes replace the visual. A new authoritative snapshot clears slots previously owned by replication while preserving unrelated local equipment. Mount synchronization, local-player tagging, and alive-state updates no longer scan on clean render frames.
- `src/ui/game_plugin.rs`, `automation.rs`, `addon_runtime/mod.rs`: a clean UI frame skips screen sync, spellbook pointer hit-testing, automation processing, addon application, and addon watcher reload handling. Active cooldown progression runs on `NetworkTick`, not the render schedule.
- `src/sound/runtime.rs`, `runtime_ambient.rs`, `runtime_music.rs`: footstep attachment is relevance-driven; ambient/music reconciliation follows input or playback removal rather than clean-frame polling.
- `src/ipc/plugin.rs`: empty-queue dispatch condition.
- `src/rendering/model/animation/bevy_curves.rs`, `bevy_player.rs`: M2 curves and controller-to-Bevy playback binding. M2 sequence policy remains in `M2AnimPlayer`; paused Bevy clips are sought to that controller time, so Bevy does not advance a second clock. Bevy evaluates and blends raw TRS, then the target `BonePivot` applies the existing pivot correction after blending. On an interrupted transition, the evaluator retains the last blended raw pose before pivot and billboard passes; a stored Bevy clip crossfades that frozen pose to the new sequence. Ordinary transitions continue to seek and advance their authored source clip. `apply_billboard_rotation` remains camera/frame-driven after Bevy animation and before transform propagation.

## Tests asserting this spec

- [Native Forever loopback A/B](../wiki/investigations/world-latency-path.md#private-loopback-results--november-19-2026) measures both wake directions and checks the reported RTT. The shared UDP regression checks a packet is sent in the same update that queues it.
- Historical main-thread transport tests: **8/8** cover equal elapsed time at different render cadences, unchanged time, no-tick buffering, once-only routing, and ordered outgoing work; they do not prove the new worker lifecycle.
- `runtime-tests-transport.log`: **13/13** worker/module tests, including real Lightyear packet loopback while the main app is not updated, FIFO worker commands/replies, and shutdown/failure behavior.
- `owned-inbox-red-behavior.log` then `owned-inbox-green.log`: RED followed by **8/8** application-owned inbox dispatcher tests for FIFO, readiness, reset clearing, and queue gating.
- API tests: historical **55/55** cover queue/readiness gating and existing state mapping; the migrated adapter call sites still require full lifecycle integration proof.
- Equipment agent tests: **13 passed** plus **2 appearance-event tests**; IPC FIFO test: **1/1**.
- `worker-char-create-response.log`: **3/3** success, failure, and response-after-scene-exit tests through a separate worker App with real transport encode/decode and relay to the main inbox.
- `worker-restart-tests.log`: **3/3** worker shutdown cleanup and restart tests; `migrated-ui-reconnect-fixtures.log`: **11/11** UI/reconnect fixture checks.

## Literal frame-loop exits

Commits `dc6183f8`, `550b637a`, `9a6b6679`, `1c1d7998`, `ae222f0e`, `e9b81652`, `fc99128b`, and `00467125` remove confirmed clean-frame application work: reconnect/reset lifecycle; sound maintenance; active cooldown advancement; local mount/tag/alive synchronization; addon watcher clean-frame processing; the combined spellbook/UI clean cycle; and render-time logical network tick planning. These are scheduling boundaries, not a claim that every Bevy system or every active presentation update is event-driven.

Rendering, remote interpolation, camera-facing billboards, input needed for active interaction, and active UI presentation remain render-frame-driven. Bevy's M2 pose evaluation runs in its `PostUpdate` animation stage before transform propagation; it is not a separate 60 Hz animation worker. On 2026-09-08, pre-fix current InWorld CPU observations were 306.86% and 304.85% of one core; post-fix observations were 279.27% and 281.09%. The repeat was not controlled: remote entities and clocks differ. `4cfe7bfb` removes a proven constant-pose `Changed<Transform>` invalidation, but CPU/FPS improvement is not established and the CPU goal remains unresolved.

## Native evidence (2026-09-07)

- Empty-stage login reached InWorld. A 10-second unfocused sample recorded **265.779%** one-core CPU and **503.746 application updates/s**. The prior intact Empty sample recorded **293.279%** and **422.366 updates/s**. Different clock ranges and runs make this non-causal; it does not establish an idle-work reduction or CPU fix.
- A full-world client logged in, entered the world, and completed routed Who and friends requests. Earlier white/dark smoke and slab-allocator errors predate this work and do not establish equipment-event causality. Separately, native `--screen m2debug` at `206f844f` rendered `data/models/126487.m2`: `dump-scene` reported it displayed, the retained screenshot is available, and paired trees show 25 changed bone positions. `--screenshot-regression` bypasses the custom animation plugin, so it is not animation evidence. Test clients were stopped.

## Completed behavior proof

- [x] Forced disconnect: `4d3c7ed6` stores the server notice, requests the worker's real Lightyear client disconnect, and preserves the notice for existing lifecycle policy. At `1cce4171`, an authenticated InWorld client matched the server netcode connection; an admin kick produced real `Disconnected`, InWorld → Login, visible `LoginRoot`, and zero links/replicas. Hidden semantic scene entries remain.
- [x] Ordinary reconnect: client `1057253` reached InWorld on test-server PID `483229`; restarting that server as PID `1060054` produced a transport timeout, a new client connection ID, authentication, and a second InWorld entry with the human player and routed `Who Theron` one-result reply.
- [x] Offline model lifecycle: `f616f48a` runs the real CharSelect asset path: human + helm spawn and Bevy motion, root/joint/helm removal, then a second spawn with animation and attachment motion. `206f844f` also makes deferred binding teardown atomic: reassignment, recursive despawn, and retained-owned cleanup pass **3/3**; binding tests **11/11** and offline lifecycle **1/1** pass with fmt/check.

## Evidence boundaries

Pixel/GPU scene equivalence and controlled CPU/FPS impact were not measured here. They are not implied by the completed behavior proof and are not additional implementation requirements of this spec.

## Out of scope

Renderer FPS caps, CPU/worker limits, wire-format changes, production deployment, or claiming all Bevy internal systems have been reduced to five callbacks.
