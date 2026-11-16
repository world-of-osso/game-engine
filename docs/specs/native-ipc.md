# Native IPC diagnostics

> Root `src/` paths below name files deleted with the [retired Bevy client](godot-conversion.md#retired-bevy-client-user-decision-2026-10-02).

Native Godot diagnostics serve the existing public engine CLI through `godot/rust/src/ipc.rs`, using the original wire definitions exported by `game_engine_network::ipc_wire`. Architecture context: [Godot conversion](../wiki/systems/godot-conversion.md). Six diagnostics have bounded accepted proof; `ExportScene` is an additional implementation slice pending MAIN integration/runtime proof. Neither completes the broader [conversion tooling contract](godot-conversion.md).

## What it must do

### Lifecycle and transport

- [ ] `NativeIpc::start() -> Result<NativeIpc, String>` returns success only after binding `/tmp/game-engine-<own PID>.sock`; runtime, thread and bind failures are explicit.
- [x] Preserve `peercred-ipc` v0.2.0 at `dc0093cf4103b6bd887fc5941132fd9d4293e22e`: original MessagePack framing, socket mode, receive limit and single-request connection behavior. Identify peers without adding authorization absent from the legacy engine.
- [x] Tokio handles only wire values/channels. Godot objects, registry reads, viewport readback and response construction stay on the main thread; no unsafe `Send` implementation.
- [ ] Main-thread exit disconnects capture callbacks, stops and joins the worker, cancels connection tasks and removes only the own-PID socket. Never scan/remove another instance's sockets or replace Godot's process signal handlers.
- [x] Preserve all 129 original request definitions through the shared wire source (accepted six-diagnostic source proof).
- [ ] Requests the client does not serve dispatch to `Response::Error` (`native IPC: unported request …`), not successful placeholders or gameplay side effects; the unported set and reasons are in the [conversion wiki](../wiki/systems/godot-conversion.md#native-ipc-request-coverage). All 129 variants deserialize through shared definitions; exhaustive runtime coverage remains unproved.
- [x] The unchanged fixture exits normally within its 10-second bound and removes its own-PID socket.

### Windows release transport

Windows uses a local-only named pipe `\\\\.\\pipe\\game-engine-<pid>` instead of the Unix own-PID socket. It retains the same 4-byte little-endian length prefix, MessagePack values, 4 MiB receive limit, worker cancellation and main-thread dispatch. Closing the server releases the pipe; no Unix filesystem cleanup runs on Windows. The existing Linux CLI is not a Windows client.

### Diagnostic surface

- [x] `Ping` returns the original `Response::Pong`, preserving plain CLI `pong` and JSON `"Pong"`.
- [x] `DumpTree` returns `Response::Tree` containing live node names, native instance identities and available local transforms/visibility. Preserve two-space hierarchy indentation and case-insensitive name-only filtering: matched nodes do not imply ancestor/descendant matches; no matches yield empty text.
- [x] `DumpUiTree` reads every mounted `RegistryUi::registry()`, preserving the original frame text: type, resolved/stored size, visibility, strata/level, layout, position, alpha, scale, widget values, password masking and texture detail. Sort roots by name within each registry. Match the complete main frame line case-insensitively; a matched frame includes its descendants.
- [x] `DumpScene` exposes the fixture's live camera FOV/local position/current state and mesh surface count/visibility-in-tree.
- [ ] `DumpScene` reports each live game object's identity, replicated collision and animation, and actual collision-layer enablement. A missing collision body or animation is reported as absent; numeric server GO state is not replicated.
- [ ] `DumpScene` returns live rendering-semantic data, including actual camera FOV, light energy, model bounds, meshes and spatial hierarchy. Preserve the legacy dispatcher's behavior of ignoring its filter. Never report synthetic character/model properties.
- [x] `Screenshot` captures the owning viewport after `RenderingServer.frame_post_draw`, returns actual WebP bytes in `Response::Screenshot`, and preserves original lossy quality 65%. Independently changed 2D and actual 3D pixels must appear in captures at viewport size; missing/freed viewport, missing pixels, encoding or signal connection failure is explicit.
- [x] `Performance` preserves `fps`, `frame_time_ms`, `focused` in `Response::Performance`. FPS comes from the engine's measured average; frame time from consecutive main-thread process observations; focus from the containing window. Missing/nonpositive measurements remain `None`, never fabricated constants.

### Ground probe

- [ ] `probe-ground <x> <y> <z> <dir_x> <dir_z>` reads live ground admission at the given Bevy coordinates. It reports the proposed move, support, forward landing candidates and verdict, plus Godot column and horizontal ray hits separately for WMO, M2 and game-object collision layers, including collider identity. It does not move the player. Live proof remains pending.

### Passive fixture state

`GameClient.ground_areas_state()` passively exposes ordinary received86636 DynamicObjects as `state_json` (`areas`: identity, caster, spell, centre, radius, hostile). Received entity disappearance owns removal. Missing/invalid position, radius or actual caster/viewer faction is an explicit `error`, never a fabricated empty area list. The observer retains the JSON string unchanged so server IDs remain integers; querying neither selects/casts nor sends a server request. The [harness contract](bot-harness.md#rain-of-fire-avoidance) defines the separate named escape policy.

`GameClient.account_state()` exposes `pvp_snapshot_json` as the latest received nullable `PvpSnapshot`, without sending a query. It also exposes `local_player_epoch` (adopted) and `local_server_epoch` (received), with absent epochs reported as null. Battleground wait loops use this passive state rather than repeatedly requesting full server snapshots through `pvp status`; the public CLI's existing refresh behavior remains unchanged.

`BG_NETWORK_TRACE` enables private Lightyear UDP/message metadata traces (including serialized wire byte counts), post-UDP-read batch timestamps before Netcode decoding, post-decode worker relay timestamps, and native PvP apply timestamps. It changes no protocol fields, channel policy, or deadlines. `tracing-subscriber` is a direct dependency only to expose these existing transport diagnostics; already present transitively.

### Scene export

- [x] `ExportScene` writes the original `SceneSnapshot` JSON through the shared `game_engine_core::scene_snapshot` types/writer (externally tagged `NodeProps`, labels, optional transforms, recursive children; schema unchanged). Success returns `Response::Text("scene exported to {output_path}")`; tree, metadata, encoding and file-write failures return `Response::Error`.
- [x] A screen the original described with a `SceneTree` resource exports that tree's labels and props from live native state (`godot/rust/src/scene_export.rs`). The root carries the original label, `Scene` props and `transform: null`; a node's transform is its live transform relative to the nearest exported ancestor with a node (global under `InWorldScene`); a node without a backing node exports `transform: null`.
  - `InWorldScene` (`src/scenes/inworld_tree.rs`): one `Player` per player unit (name, `is_local`, `PlayerModel` loader input, its `{stem}00.skin`, `display_scale` only for a creature-display form), one `Npc` per NPC (`template_<template_id>`, replicated `display_id`, `NpcModel` loader input and skin, `NpcVisualRoot` display scale), `Camera`, and the world sun as `EnvironmentSun`.
  - `CharSelectScene` (`src/scenes/char_select/scene_tree.rs`): `Background` (`terrain:<map>_<tile y>_<tile x>`, spawned campsite doodad count) with one `Object` `WMO` per spawned WMO root (`wmo_model` metadata: listfile path of the root FDID, else the FDID, plus ` nameSet=<n>`) and the `Skybox` object; `Character` (model file name, race name, Male/Female, roster name and ID) with one `Slot:<slot>` per shown equipment entry (shoulder → both shoulders; `display:<id>` or none for an item-only entry; anchor/attachment/attachment_anchor from the placed item model); `Camera`; `EnvironmentSun`.
  - `M2DebugScene`, `DebugCharacterScene` (characters sorted by label, nine slots each, then Camera/Light/Ground) and `SkyboxDebugScene` (Camera, Skybox).
  - Values the original filled with constants come from the live nodes: camera FOV (original 60), sun class and energy (original "directional (initial; sky-managed)" lux), equipment slots (original two empty Head/MainHand), debug character race/sex/model (original fixed human male). The original's fabricated `AmbientLight` (no entity, intensity 0) is not exported.
- [x] Other screens (login, loading, character creation, menus, particle/selection/nameplate debug) had no original `SceneTree` (the original answered `no scene tree available to export`). They export the live containing Window as the root with selected actual `Camera3D` (`Camera { fov }`), `Light3D` (`Light { kind: native class, intensity: energy }`) and M2 roots by `m2_source_path` metadata (`Object { kind: "M2" }`); nonsemantic groups are skipped and their local transforms accumulated; empty/malformed metadata fails explicitly.
- [x] Never infer model paths from names, bounds, skeletons or batches; terrain chunks, doodads and UI are not exported as nodes (the original exported none of them).

### Client requests

- `death stuck` sends the server's `UseStuckEscape` request on `DeathChannel` and reports submission. The server decides whether the escape succeeds.

The client answers these from its live state (`godot/rust/src/ipc/dev.rs`, `world.rs`, `items.rs`) in the original response text; other requests reach the unported error.

- [x] `status network`: bridge endpoint, game state, Netcode `Connected`, client id, zone, replicated entity count, local player, chat messages.
- [x] `status sound`: sound node present, mute and master/ambient volumes from options, ambience playing, playing audio players.
- [x] `status terrain`: map, the map request's tile, load radius, initial/loaded/pending/failed tiles, server-requested tiles, heightmap (parsed) tiles, process memory, parsed-model cache entries, terrain and liquid material counts. The original's Bevy asset-store counters (images, meshes, M2/effect materials, composited textures, model byte estimates) have no native store and are not reported.
- [x] Zone: the MCNK area under the local player and its root zone; a position no loaded chunk answers keeps the last zone (original `CurrentZone`).
- [x] `map position`, `map waypoint add|clear` (the reply is the position text; scripted movement clears the waypoint): zone, the local player's x,z, waypoint; no death state, so no graveyard marker (`-`). No local player is an error.
- [x] `death release-spirit` and `death resurrect-at-corpse` send the same server requests as the death UI. Submission is not proof of server acceptance; inspect `death status` for the resulting state.
- [x] `map target`: `none`, `missing`, or the target's name, server entity, x,z and ground distance from the local player.
- [x] `camera set`: the original angle validation and reply; the live camera follows the new orbit.
- [x] `movement forward|stop`: the original duration/heading validation; forward steps along the heading for the duration, manual movement input or a modal cancels it, stop reports one stop input.
- [x] `movement trace-start` starts a bounded 2048-frame diagnostic history; `movement trace` reads it as JSON without changing movement. Each predicted frame records time, positions, before/after ground height and source, WMO placement/group when applicable, vertical velocity, grounded and falling state.
- [ ] Each trace frame records live local-player animation IDs, sequence state, per-bone local-rotation differences from the sampled pre-IK pose, the maximum deviation, and the FootSnapshot. When the sample is unavailable, `pose_diagnostics_missing` identifies the missing local-player, visual, animation, or skeleton link. This diagnostic path must work in release builds.
- [x] `hover --x/--y|--npc|--gameobject`: pointer motion through the root window at the point, the nearest named NPC in front of the camera (1 yd above its origin) or the game object of that template entry in front of the camera nearest the player, the one `quest interact --gameobject` uses (halfway up its model's bounds), driving hover tooltips; outside the window or no such NPC or object is an error.
- [x] `group roster|status`, `group invite|uninvite`, `emote`, `spell cast|stop`: preserve the original submission texts (not connected is the original error; a spell target defaults to the current target, `none` or a server entity).
- [ ] Native `spell cast` controller parity: source implementation routes explicit IDs or unambiguous natively known names through the same casting controller as input, including effective-spell resolution and client-only auto-attack initiation, rather than a raw-intent alternate path. Scoped Rust/native gates remain pending. Auto Attack6603 emits the normal attack request, not a fake spell cast. Non-world/input-disabled state, absent named-spell metadata and ambiguous/unlearned names fail explicitly. Submission acknowledges a native action, not server admission or cast success; explicit targets do not select another unit.
- [x] `quest list|watch|show`: the replicated quest log and watch list.
- [x] `quest interact --npc <name>`: the nearest NPC of that name is targeted and looted (lootable corpse, auto-loot off), only targeted (other corpse) or interacted with; else the nearest game object of that name is used (a mailbox expects to open); else the player of that name is targeted. `quest interact --gameobject <entry>` uses the nearest gameobject of that template entry, even when an NPC has the same name; missing objects are errors. The server checks range. A survival workbench or campfire opens the survivor's crafting window, as a right-click on it does, without a server use.
- [x] `loot take-all` (`quest take-loot`): `LootSlot` for every slot of the open loot window; the reply lists them; no window is an error.
- [x] `status bags`, `inventory list|search|whereis`: the live bags (the original read the last auction-house inventory query), with the item catalog's required level; the guild vault and Warband bank (`status guild-vault|warbank`) list the last contents the server sent, without item names, as the original.
- [x] `inventory use --item-id N`: uses the first bag stack of the item as a right-click on its bag slot does (`C_Container.UseContainerItem`: equip or use; a survivor uses its fishing pole); no such item in the bags is an error.
- [x] `item info`: the DB2 item catalog (`ItemSparse`, including `ExpansionID`); the appearance is known when the item is in the bags or equipped. The original read a generated item table its line parser never matched.
- [x] `presence status`: the local player's replicated presence.
- [x] `mail status|send|read|take-item|take-money|return|delete`: status is the original text (shared `godot/ui-model/src/ipc/mail_format.rs`: mailbox, pending senders, mails sent since it opened, inbox); send and inbox actions need an open mailbox (`no mailbox is open`) and go through the native `MailSession` as the MailFrame's own requests, answering at once (`mail send queued to …`, `mail <id> <action> queued`).
- [x] Formatters free of Bevy types are shared with the original by `#[path]` (`godot/ui-model/src/ipc/format_shared.rs`: group roster/status, spell identifier; `godot/ui-model/src/ipc/mail_format.rs`). Those over Bevy resources are re-stated natively with the original file:line.
- [x] `status character-stats`: the selected roster entry (name, level, race, class), the local player's replicated health, mana, class resource, speed, money, presence and combat flag, the server's last rest state and the zone.
- [x] `trade status` and the trade actions: an action sends its request and is answered by the server's next `TradeStateUpdate` (its error, its message with the status while a trade remains, or the status); not connected is the original immediate error. Requests can therefore wait for the server (`ipc::Reply`), with the original's absent response deadline.
- [x] `combat log|recap`: the newest 200 received `CombatLogEvent`s, including player and pet sources without observer filtering. Preserve kind, source, target, spell, amount, aura and text fields; include catalog spell names, server `timestamp_unix_ms`, and extra spell id/name when present. Source and target are server entity bits.
- [x] `map waypoint add` walks there: the original grid path search around segments the movement rules (walls, slope, step height) change, smoothed to the furthest walkable node; the player faces the next node and runs forward until within 0.8 yd, which clears the waypoint; manual movement input clears it.
- [x] Terrain height, area and footstep surface take the tile and chunk from the coordinates by index arithmetic (TrinityCore `GridMap::getHeight`), not the authored MCNK bounds, whose sub-millimetre gaps had no height or area.

## How it works

- [Godot conversion architecture and current proof boundaries](../wiki/systems/godot-conversion.md)

## Implementation inventory

- `godot/rust/src/ipc.rs` — own-PID worker, typed request/reply queue, main-thread dispatcher, actual post-draw capture and lifecycle cleanup.
- `godot/rust/src/ipc/tree.rs` — actual native hierarchy and rendering-semantic dumps.
- `godot/rust/src/scene_export.rs` — semantic scene trees per screen; `godot/rust/src/ipc/export.rs` — writer and the selected camera/light/M2 export for screens without one.
- `game_engine_core::scene_snapshot` — MAIN-owned shared original JSON types and file writer; schema unchanged.
- `godot/rust/src/assets/mod.rs` — MAIN-owned `M2_SOURCE_META` loader-input metadata on real M2 roots.
- `godot/rust/src/ipc/ui_tree.rs` — mounted registry traversal and original UI dump text/filter behavior.
- `godot/rust/src/movement_trace.rs`, `godot/rust/src/animation/mod.rs`, `godot/rust/src/foot_ik.rs`, `godot/rust/src/world.rs` and `godot/rust/src/gameplay.rs` — bounded movement samples with local post-IK pose diagnostics.
- `game_engine_network::ipc_wire` — MAIN-owned export of the single original wire definitions, not a native protocol copy.
- `godot/rust/src/lib.rs` and `godot/rust/Cargo.toml` — MAIN-owned lifecycle hooks, registration and dependencies.
- `src/bin/game-engine-cli/`, `src/ipc/mod.rs`, `src/dump.rs`, `src/ipc/plugin/scene.rs` — original public CLI and legacy diagnostic contracts. Shared wire definitions are extracted to `godot/network/src/ipc/wire.rs`; root API re-exports remain compatible.

## Tests asserting this spec

- `native_debug_screen_fixture m2debug|debugcharacter|skyboxdebug --skybox-fdid 525142` — public CLI `export-scene`; `godot/tests/{m2debug,debugcharacter,skyboxdebug}_screen_flow.gd` check labels, props and transforms against the live nodes.
- `native_input_fixture dev-ipc` (`godot/network/examples/native_input_fixture/dev_ipc.rs`) — every client request above through the public CLI against the fixture server: exact replies, the intents the server decodes (group invite/uninvite, emote, spell cast/stop, `InteractNpc`), seeded bags/quest log/presence.
- `native_input_fixture charselect-export` (`godot/tests/charselect_export_flow.gd`) and `native_input_fixture dev-ipc` (`world_dev_ipc_flow.gd` `check_export`) — character select and in-world snapshots against the live scene.

- `godot/network/examples/native_ipc_fixture.rs` — parent invokes actual public CLI after native READY; retained six diagnostics/captures/normal-exit checks plus public `export-scene` before captures, exact plain-text response and written JSON. A directory output path must produce the original explicit write error; later capture requests still run.
- `godot/tests/native_ipc_flow.gd` — retained diagnostic/pixel oracles plus independent exported-JSON checks: schema/tag/TRS arrays, omitted groups/UI/procedural mesh, direct Camera→Light/M2 ancestry, exact loader input, native FOV75/energy2.5 and analytically authored compensated transforms. Camera `(0,0,3)`; skipped group `(4,2,-6)`/Y90; light `(1,3,2)`/X60 becomes camera-relative `(6,5,-7)`; M2 `(-2,1,3)`/Y−90/scale0.5 becomes `(7,3,-4)`/identity quaternion/scale0.5. MAIN observed these assertions and directory-write failure pass at `c33da2a8` with Depot `nsmjhqpnzt` build0 and native parent0; [evidence SSOT](../wiki/systems/godot-conversion.md#native-exportscene--accepted-bounded-pass) retains exact revisions, legacy-decoder limits and MAIN-accepted independent1573 bounded PASS at `3ea4580c`, with root check0 and known rootfmt FAIL.

MAIN-observed pre-implementation RED: `/tmp/claude/native-ipc-third-runtime-red.log`, October 1, 2026. Actual Login READY precedes public CLI `ping` failing with `No such file or directory`; this is socket absence, not a fixture setup failure. MAIN accepts independent1531 **bounded PASS** at formatter fix `68dfe530`: [acceptance SSOT](/tmp/claude/verify-native-ipc-diagnostics-accepted.md). Scope: six public diagnostics and the unchanged fixture's normal exit/own socket cleanup, not full conversion.

Export RED at `d1981968`, October 1, 2026: `/tmp/claude/native-export-scene-first-red-runtime.log` records READY PID635186; retained `data/diagnostics/native-ipc-635183/export-scene.stderr` records public CLI `ExportScene` unported failure (parent exit1). Depot `330ww90wlr0`; the existing six diagnostic requests passed before RED. This is missing consumer behavior, not setup failure. New export implementation has no compile/runtime GREEN or full semantic acceptance yet.

- `native_input_fixture dev-ipc` + `godot/tests/world_dev_ipc_flow.gd` — public CLI against the live client: exact status/map replies, vendor tooltip on `hover --npc`, cleared on a sky point, camera forward after `camera set`, eastward `PlayerInput`s, 7 yd and one stop for `movement forward --seconds 1 --yaw-degrees 90`, `movement stop` ending a 30 s run, and the error replies.
- `game_engine_godot::movement_trace` tests — quaternion angular differences and serialized per-bone/foot-IK trace diagnostics.

## Known gaps (current cycle)

- [ ] MAIN must integrate dispatcher, shared schema/core dependency and real M2 metadata, compile on Depot and run the independent export JSON oracle. Malformed/empty metadata and write errors lack dedicated native runtime assertions; nonuniform-scale shear/top-level spatial exceptions are not established by this bounded TRS fixture.
- [ ] Root formatter gaps remain MAIN-owned; formatting this slice does not establish root `cargo fmt --check` acceptance.

- Native hooks register `mod ipc`, store `Option<ipc::NativeIpc>`, start in ready, poll every process frame and take/drop in exit_tree before singleton teardown. A worker-disconnection error logs and drops the service. Accepted proof uses fresh Depot `tc318dqwqh` extension build0, retained unchanged fixture from `66r8d2ncdx`, and fresh native PID421404 runtime0; exact provenance and boundaries live in the acceptance SSOT above.
- Historical first-build E0599 and independent1524 overall FAIL for `semantic_label` length remain preserved in [historical report](/tmp/claude/verify-native-ipc-diagnostics.md). Extraction `68dfe530` resolves that finding under independent1531; inherited `NativeWmoGroup.fdid` warning and root/UI readability debt remain uncleared. Lifecycle/startup error requirements remain unchecked beyond the demonstrated normal own-fixture boundary.
- [ ] Full semantic parity and light/model runtime cases are unproved: native spatial names/model bounds are live, but legacy character race/gender/name/ID, background model/doodad counts, equipment-slot anchors and camera-frustum/raycast `is_displayed` semantics have no equivalent typed native snapshot here. Mesh/model `is_displayed` means actual Godot visibility-in-tree, not legacy occlusion/frustum evidence.
- [ ] Focus transitions and numerical timing accuracy are not asserted by the existing fixture. Native frame time is observed wall-clock interval, not the legacy diagnostics smoothing algorithm.
- [ ] Unported-request errors, concurrent/malformed/disconnected requests, startup failures and repeated lifecycle boundaries lack additional runtime assertions. Preserve the original absence of a server response deadline; an unresponsive main thread/render loop can leave callers waiting until shutdown.
- [ ] The unchanged transport rejects received payloads above 4 MiB. Large captures/dumps can exceed that serialized limit; no resizing, truncation, alternate transport or invented fallback is supplied. HDR viewport color equivalence, viewport reparenting after initial capture registration, WebP maximum extent and general signal/crash cleanup remain unproved.

## Out of scope

- Requests whose native feature does not exist (no state and no server-update receive) stay unported; see the [coverage matrix](../wiki/systems/godot-conversion.md#native-ipc-request-coverage).
- JS automation, other exports and debug-screen conversions: separate requests/features, not silently covered by `DumpScene` or this selected-node `ExportScene`.
- CLI/wire redesign, stale socket cleanup, UID authorization, process signal replacement, synthetic screenshots/performance and alternate renderer paths: not authorized.
- Shared integration, dependency/lock changes, deployment, operational proof, readability/check/final gates and broad conversion acceptance: MAIN-owned.
