# Godot Stormwind FPS

The Godot client ran Stormwind at about 13–20 FPS (debug build, 1280x720, headless cage, Vulkan, AMD 890M), with about 6,400–7,400 draw calls. Hiding categories in a probe showed where the cost was. Draw calls were a real cost, but per-frame animation processing was a larger one. Three changes, each taken from the original client or from retail, bring the same views to about 20–25 FPS and about 4,300–5,000 draws. A fourth change (doodad animation LOD plus manual skeleton processing) brings the indoor view to about 31–38 FPS. The rest of the cost is the draws that remain.

## Method

`GameClient.frame_stats()` reports last-frame wall milliseconds for each client step and `client_process_ms`. `nodes_ms` sums each Rust node class's process/physics callbacks since the previous GameClient boundary; GameClient overlaps its steps. `attachment_gates_ms` covers attachment-gate calls in the same interval and overlaps either node callbacks or client steps. These timers add measurement overhead; the overlapping values must not be added together.

- The probe is an untracked scratch script, `godot/tests/_probe_draws.gd`. It enters the world as agent account `fb_fps`/`fbtest`, character `Fbfps`. It waits until every object has spawned (8,059 objects, 0 failures). It then averages the monitors over 30 frames for each variant: `Engine.get_frames_per_second` and the `RENDER_TOTAL_DRAW_CALLS/OBJECTS/PRIMITIVES_IN_FRAME` monitors.
- For each A/B pair, the "before" variant is forced from GDScript in the same session:
  - Doodads: every root is set visible and its `M2Animation` is set processing. The cull only writes when its cached state changes, so these forced values stay.
  - WMO groups: every batch is re-shown from `RenderingServer.frame_pre_draw`.
- Other agents share the host and GPU (load 6–20). One variant varied by up to ±5 FPS between runs, so this page reports ranges. Only differences seen in every run are claimed.
- Two spots:
  - Indoors: Fbfps at (-8785.9, 820.7, 97.65).
  - Stockade exit: (-8766.11, 845.50, 88.00), with the outdoors in view.

## Target and Bevy baseline

Target (user, 2026-10-28): at least 120 FPS (8.3 ms per frame) in Stormwind both outdoors and indoors, in a release build at 1080p. The user described the then-observed 7–55 FPS as unusable. The later Windows measurements below meet 120 FPS for the two tested views under the recorded load; they do not qualify other hardware or scenes. The engine stays Godot.

No Bevy Stormwind FPS measurement was found in `docs/`. The retired Bevy client's recorded in-world numbers:

| Bevy build | Scene | FPS | Source |
|---|---|---|---|
| release `bff94c42`, 1280×685 | Northshire spawn, 9 tiles (~9,900 doodads, 81 WMOs) | 9–24 | [movement-performance](movement-performance.md#release-in-world-fps-profile-2026-09-24) |
| dev `00e7b3b0`, all text enabled | InWorld, 71 remote entities | 12.3 | [rendering-pipeline](../systems/rendering-pipeline.md) |
| dev, Mailbox present fix `89f58874` | InWorld, unfocused | 28.4–29.3 | [rendering-pipeline](../systems/rendering-pipeline.md) |

The user also observed less than 20 FPS for a similar Stormwind scene in the Bevy client (not reproduced here). No measurement compares the two engines in the same scene.

## Material uniform updates (2026-10-28)

A symbolized release profile at the indoor spot attributed about 30% of main-thread time to `MaterialStorage::_update_queued_materials` and 14% to `RenderingServer::free_rid`. Each changing light rebound thousands of material parameters and replaced the terrain cubemap. The fix binds scene-light and fog flags on first use, writes changing water values as global shader parameters, and updates the six faces of one cubemap in place. A changing global texture alone would still queue its dependent materials in Godot's renderer.

Back-to-back release harness samples on the same host were 7–9 FPS / 116.95–145.11 ms before and 21–55 FPS / 19.06–46.03 ms after; a later after sample was 18 FPS / 54.55 ms. These are noisy instantaneous readings, not controlled averages. Both runs logged missing asset receipts, and the cage produced 1280×720 screenshots despite the 1920×1080 request. The captures have 44.51 dB PSNR; visual equivalence and the requested resolution remain unproven.

The 20-second post-change main-thread profile (1,759 samples) showed top self costs: render-list submission 5.42%, `std::thread::current` 4.42%, `pthread_mutex_lock` 4.39%, `Node3D::_propagate_transform_changed` 3.25%, and godot-ffi main-thread checking 2.82%. A loaded offline world fixture changes light time and observes zero light-binding material writes. The water, legacy water, retail fog, and terrain pixel fixtures passed; the offline world fixture also reported missing asset receipts.

## Where the frame went (before)

| Variant (Stockade exit, all objects) | FPS | Draws |
|---|---|---|
| Everything | 13.5–14 | 6,337–6,377 |
| All WMOs hidden | 12–13 | 5,171–5,194 |
| All doodads hidden | 17–19 | 2,583–2,598 |
| Terrain hidden | 14–16 | 5,428–5,433 |
| Units hidden | 12–14 | 5,912–5,913 |
| Nothing drawn, processing on | 21–32 | 2 |
| Nothing drawn, WorldObjects processing off | 43–47 | 2 |
| Nothing drawn, WorldObjects + WorldUnits processing off | 228–307 | 2 |

- **Draw breakdown:** doodad M2 batches are about 3,780 draws, WMO batches about 1,180, terrain chunks about 940, units about 460.
- **Instance counts:**
  - 7,997 doodads (12,393 batch instances), each with a `WowAnimationPlayer`.
  - 62 WMOs (4,597 batch instances).
  - 2,684 terrain chunks.
  - About 50 NPCs with about 9,000 bones.
- **Main result:** with nothing drawn, per-frame processing alone held the client at 21–32 FPS.

## Changes

1. **Retail scenery distance for ADT doodads.** This landed inside `8fdc22d0`, swept in from the shared index; the code is in [scenery.rs](../../../godot/rust/src/terrain/scenery.rs).
   - Rule (build 12340 `CMapObj`): the largest axis of the transformed M2 header render box (`0xA0`) picks a class, with inclusive limits of 1/4/15/100 yd. The class draws the doodad within 30/100/200/750/1250 yd of the box center.
   - Source: as reproduced by solarityclient `crates/runtime/src/application/m2_spatial.rs`, with `environmentDetail` at 1.
   - A hidden doodad also stops animating.
   - Retail's 5/10/15/20/50 yd fade band before the far radius is reproduced ([doodad-scenery-distance](../../specs/doodad-scenery-distance.md)): a fading doodad's opaque batches switch to a blended variant of their shader, and switch back at opacity 1, so fully opaque doodads stay in Godot's opaque pass. The fade variant keeps depth writes, and a fading doodad casts no shadow.
   - In-world check (Fbfps moved to Goldshire, WoW (-9470, 100, 60)): orbiting the camera moved Doodad12555 through opacity 0.099 → 0.539 → 1.0 → 0.369 → 0.157 → 0.091, and hid it once past the far radius. The same frame was captured as drawn, forced to opacity 1, and hidden. Over the doodad's pixels, the drawn frame sat at 0.860 (median) of the way from hidden to opaque for Doodad12266 at opacity 0.861, and at 0.450 for Doodad12267 at opacity 0.449. Before shadows were turned off for fading doodads, their unfaded shadows pulled these readings toward 1.
   - Result: about 1,400 of 7,997 doodads are drawn. Draws fell 6,393–7,490 → 4,269–5,090, and FPS rose 13–14.5 → 19–26 in the same session.
   - Screenshots with the cull and with every doodad forced on differ in 3 pixels indoors and 25 pixels at the Stockade exit, out of 768k. Those pixels are animation timing.
2. **NPC animation LOD** (`0be4373f`), a port of the original client's [npc-animation-lod](../../specs/npc-animation-lod.md).
   - An NPC samples its pose every frame within 30 yd of the camera, every other frame to 60 yd, and never beyond 60 yd.
   - An NPC off screen last frame (`VisibleOnScreenNotifier3D` over its batch bounds) is not sampled either.
   - The clock and crossfades keep running. A change skipped while frozen is written on the next sampled frame.
   - In practice about 11 of about 50 NPCs sample; the rest are frozen (13 far, about 25 off screen).
   - Result: toggling unit animation off went from +9.5 FPS (18.5 → 28) before the LOD to about 0–3 FPS after it.
3. **WMO portal culling** (`1723b9cf`), a port of the original client's `cull_wmo_portal_visibility`, in [portals.rs](../../../godot/rust/src/wmo/portals.rs).
   - The original client's rules are carried over: the Retail/WebWowViewerCpp traversal, the MOGI box plus floor-below camera group, polygon clipping against the frustum, and the 1.5 yd portal-plane rule.
   - About 1,600 of 4,597 WMO batches are hidden, but draws fell by only 60–140. Most hidden groups were already outside Godot's frustum.
   - No FPS change could be separated from the noise.
   - Screenshots with the cull and with it forced off differ in 2 pixels indoors and 57 pixels outdoors (foliage sway).
4. **Doodad animation LOD and manual skeleton processing** (user decision: doodads take the NPC LOD; [npc-animation-lod](../../specs/npc-animation-lod.md)).
   - Cause of the remaining ~20 ms: every doodad `Skeleton3D` (all 7,997, drawn or not) ran an engine internal process each frame. The default `modifier_callback_mode_process` (idle) enables it even with no `SkeletonModifier3D` to run. With the doodad `M2Animation`/`M2MaterialAnimation` nodes not processing, `WorldObjects` still reported 7,997 `Skeleton3D` internal processors, and disabling `WorldObjects` processing still raised FPS.
   - Fix 1: `build_skeleton` sets `MODIFIER_CALLBACK_MODE_PROCESS_MANUAL`. M2 skeletons have no modifiers; pose writes still mark the skeleton dirty and update the skin (Godot 4.7.2 `skeleton_3d.cpp`: `_make_dirty` → `_update_deferred`, independent of the mode).
   - Fix 2: the in-world doodad cull drives doodad animation instead of per-node `_process`. It uses `AnimationLod` from [lod.rs](../../../godot/rust/src/animation/lod.rs) (the NPC thresholds): not drawn, box outside the view frustum, or center beyond 60 yd → no sample; 30–60 yd → every other frame, staggered by unique ID; within 30 yd → every frame. A sampled frame advances by all time owed since the last sample (`DeferredClock`), so a doodad resumes at the current clock time. Material animation samples the shared material clock on the same frames. This matches solarityclient, which culls static placements from their bounds before advancing playback (`terrain_frame/m2.rs`).
   - Campsite doodads are not driven by the cull and keep processing every frame.
   - In practice at the indoor spot: of 1,387–1,389 drawn doodads, 519–523 are beyond 60 yd, 824–831 are off screen, 36–39 are 30–60 yd, and none are within 30 yd and on screen. 149 drawn doodads have a varying pose.
   - A/B (indoor spot, same session, 60-frame averages, 2 runs × 3 cycles, load 5–7): new (LOD + manual skeletons) 31–38 FPS; before (drawn doodads processing every frame + idle skeletons) 25–28.5 FPS. The new variant was faster in all 6 pairs. Splitting the two: LOD with idle skeletons 26.5–37; every-frame processing with manual skeletons 30.5–41. The manual skeleton mode is most of the gain; the LOD's own share is within the noise at this spot, where almost nothing drawn is on screen and near. The "before" variant also advances the LOD-sampled doodads a second time, which overstates its cost slightly.
   - A half-rate doodad still animates: Doodad5820806 at 36 yd, on screen through the doorway, changed its bone poses over 0.5 s and 398 pixels changed in a 120 px box around it (screenshots from the scratch probe).

## Remaining cost (after)

- **Doodad animation:** resolved by change 4. Before it, turning `WorldObjects` processing off and on gave 20.7/21.0/21.1 FPS off versus 14.4/11.3/16.4 on, about 20 ms per frame; most of it was `Skeleton3D` internal processing, not the animation nodes.
- **Draws:** about 4,300–5,000 remain. Of these, doodads are about 1,500, WMO batches about 1,300–1,600, terrain about 950, and units about 450–900.
  - Merging each WMO group's batches into one multi-surface mesh would cut instance count, not draw calls: Godot draws each surface separately.

## WMO doodads (branch `wmodoodadcost`)

WMO doodads (merged `17e44dfa`, `7e839a73`) add 8,694 `WmoDoodad` nodes at the indoor spot, about 49k nodes in all (each has a `Skeleton3D`, its internal `PhysicalBoneSimulator3D`, a `WowAnimationPlayer`, batch meshes, and sometimes attachments); 319 are drawn. The node count goes from about 67.5k (WMO doodads detached) to about 117k.

- **Profile.** `eu-stack -1` sampling of the main thread (150 samples at the hold) and timers around the three cull calls (instrumented build, 120-frame means). None of the WMO doodad nodes processes (`is_processing`/`is_processing_internal` all false); the WMO doodad cost was the Rust cull itself: `cull_doodads` walks all 16.7k doodads each frame, and for WMO doodads hashed each group into the WMO's `HashSet` of visible groups; `cull_wmos` rebuilt `HashSet`s in the portal traversal and read every batch's `is_visible` through the FFI each frame. Godot's render thread (`RenderingServer` draw loop) is the other large bucket, with or without WMO doodads.
- **Change** (`6cb884ec`). The traversal returns per-group flags (`Vec<bool>`); a WMO doodad's group test is an index; `cull_wmos` writes a group's batch visibility only when its drawn state changes. The drawn set is unchanged (`wmo_doodads_flow.gd` passes with the same counts).
- **Result.** The host's load moved between 2 and 16 during the runs, so the NPC LOD pass in the same frames (unchanged code) serves as the load reference. Before (`eac376b6`), two runs: `cull_wmos` 7.6-8.0 ms and `cull_doodads` 11.1-11.5 ms with NPC LOD at 1.1 ms; 3.6 ms and 5.3-5.6 ms with NPC LOD at 0.6 ms. After, three runs: 3.2-3.4 ms and 5.5-5.8 ms at NPC LOD 1.1; 2.9-3.2 ms and 6.5-7.2 ms at 1.2-1.4; 1.4-2.6 ms and 3.8-6.4 ms at 0.7-1.2. Relative to the NPC LOD pass, `cull_wmos` fell from 6.0-6.9x to 2.1-3.0x and `cull_doodads` from 9-10x to 4.9-5.7x, about 6-8 ms less per frame at the higher load. Whole-frame times (45-165 ms) moved with the load by more than that, so no FPS gain is claimed; detaching all WMO doodads changed frame time by -5 to +50 ms between samples in the same run.
- **Tried and dropped.** Skipping hidden doodads until the camera could reach their far radius cut nothing measurable (`cull_doodads` 5.4-6.1 ms either way) and was reverted.
- **Screenshots.** Same spot, `eac376b6` vs `6cb884ec`: 565 of 921,600 pixels differ, all around the animated props next to the player and the FPS counter.
- **Remaining.** About 5 ms of `cull_doodads` (all doodads, fade and animation LOD per doodad each frame) and 2-3 ms of `cull_wmos` (the camera-interior test over each WMO's interior floor triangles) in debug builds. The node count itself costs nothing per frame that the samples show.

## Linux Cage measurements (2026-10-31)

Engine `93ac8d4b5` release, shared-protocol `41d5928`, and private server binary `27d1a48f21`: NVIDIA RTX 5060 Ti, Forever skin, headless Cage/wlroots Vulkan, 1920×1080 at a configured 144 Hz. An output-management diagnostic applied the custom mode before Godot started. Godot requested disabled VSync, but Vulkan logged a fallback to enabled; this FIFO surface caps presentation at 144 Hz. The fixture reported its requested setting, not proof that the driver accepted it. Each result is a 300-frame sample with the Windows comparison poses and no per-frame render-server GPU queries.

| Pose | FPS, three samples | Main-thread CPU ms/frame | Agents.slice CPU cores |
|---|---|---|---|
| Indoor | 57.31 / 57.99 / 54.46 | 11.41 / 11.40 / 12.06 | 9.58 / 9.39 / 10.21 |
| Stockade exit | 46.90 / 70.74 / 74.15 | 13.13 / 9.29 / 8.86 | 23.25 / 12.21 / 10.45 |
| Indoor repeat | 72.59 / 70.00 / 66.72 | 8.72 / 9.15 / 9.87 | 5.17 / 6.16 / 6.77 |

A quiet admission window held new builds, but previously admitted jobs continued. Main-thread runqueue wait for the repeat was 0.00–0.02 ms/frame. One other Godot client was present before the indoor run, and two before the repeat; GPU load was shared and varied. A separate timestamp-instrumented Cage run measured roughly 4–5 ms GPU viewport time indoors, but made two synchronous render-server queries each frame and cannot be used as a query-free FPS baseline or directly paired with these samples. Actual CPU/GPU overlap and the remaining wall time are not established. Evidence, including per-second GPU and scheduler records: `data/diagnostics/fps-120-linux-2026-10-31-cage-query-free/` and `data/diagnostics/fps-120-linux-2026-10-31-cage-144hz-quiet/`.

### Symbolized Linux CPU profile

A separate diagnostic profiled the same two poses with engine `0122c9eae`, an optimized release extension with `debug=1`, and a symbolized Godot 4.7.2 release template. This is **not the shipped runtime**: the symbolized Godot has PRs 123946 and 123546, but lacks the later 123391 and font-atlas patches. Three 300-frame measurements were written per pose with the Forever skin, on 1920×1080 Cage/Vulkan at the 144 Hz FIFO fallback. Screenshots and per-frame render-server timing getters were removed from this profiling fixture. Its completion marker was absent; its log contains thousands of skeleton-disconnect errors and a render-device finalization error. The sampled records therefore qualify a diagnostic profile, not a clean runtime acceptance.

During the three-second perf captures, agents.slice used about 5.1 cores indoors and 3.6 at the exit. Two other Godot clients were present during most indoor samples; one remained at the exit. Main-thread runqueue wait was about 0.02 ms/frame. The first 300-frame sample measured 68.35 FPS indoors and 92.26 at the exit; profiling and the different runtime prevent a direct FPS comparison with the shipped binary. Mean main-thread scheduled CPU was 8.84/7.29 ms per frame. Render-thread schedstat estimated 8.07/6.21 ms per frame over the perf windows. Their combined CPU occupancy exceeded one core in both windows, so the threads did overlap; the measurements do not identify exactly where the main thread waits.

`perf` cycle-weighted self costs, normalized to each sampled thread, rank the following investigation candidates. Approximate milliseconds multiply those shares by scheduled CPU time; they are not measured savings, and the listed costs overlap larger inclusive system timers.

| Candidate | Indoor | Exit | Evidence and boundary |
|---|---|---|---|
| Reduce repeated binding/FFI work, without disabling safety checks | `std::thread::current` 14.64% ≈ 1.29 ms; class-ID lock 3.55% ≈ 0.31 ms | 7.46% ≈ 0.55 ms; lock 6.23% ≈ 0.46 ms | Main-thread self samples. godot-ffi's balanced main-thread check uses `std::thread::current`; the incomplete call stacks do not prove every sample came from that check. Measure call sites before changing them. |
| Spatial candidate indexing for doodads | `cull_doodads` self 10.07% ≈ 0.89 ms | 6.79% ≈ 0.50 ms | The broader Culling timer was 1.79/1.66 ms. The [client comparison](client-performance-techniques.md) describes reference approaches; preserve fade, animation, portal and shadow behavior. |
| Trace physics broad-phase work | BVH self 7.71% ≈ 0.68 ms | Individual AABB intersection self 3.97% ≈ 0.29 ms | The source of these samples is not proven. World-hover timing was 0.58/0.56 ms; it must not be assumed to account for all physics work. |
| Trace render material updates and submission | Uniform-set updates 6.76% ≈ 0.55 ms; render-list submission 4.63% ≈ 0.37 ms | 5.85% ≈ 0.36 ms; 7.74% ≈ 0.48 ms | Render-thread self samples. The producing materials and potential savings remain unknown. |

For context, Windows exact-master `260b3b651` thread counters gave about 6.52–7.07 ms main and 6.09–6.26 ms render CPU indoors, versus 5.49–5.95 and 4.79–5.32 ms at the exit. Those use different hardware, runtime, revision, GPU load and instrumentation; they do not isolate a Linux-specific cost. On Godot's source defaults, frame queue size is two and the requested swapchain image count is three, clamped to surface capabilities; the actual image count was not captured. `RenderingServer::sync()` waits for queued render work before each draw. The extension's `texture_get_rd_texture` lookup is dirty-gated rather than unconditional per frame.

Evidence: `data/diagnostics/fps-120-linux-2026-10-31-cage-profile-noscreenshot/` (perf data, relative per-thread reports, scheduler and GPU samples, and fixture logs), `data/diagnostics/fps-120-linux-server/` (profile binaries), and `data/diagnostics/fps-120-2026-10-30/windows-qualification-master-exact/`. GPU time remains unqualified under shared load.

### Static scenery candidate grid: loaded-host A/B

The index evaluates short-range static placements from a 100-yard horizontal grid and retains the prior candidate set for visibility transitions. Animated and long-range placements still run each frame. Three interleaved A/B pairs used the same non-shipped symbolized Godot and release `debug=1` extension at the two poses, 1920×1080 Cage/Vulkan FIFO 144 Hz and Forever. The A extension was built from `05ae361ae`; B adds the scenery-index series, now landed as `d3131172b` through `a8a435df9`. The test predates later Godot, M2 and game-object changes on master. Each run completed three 300-frame records; the diagnostic runtime logged skeleton-disconnect and render-device-finalization errors and did not emit a completion marker.

| Pose | Pair | Main CPU ms/frame A → B | Render CPU ms/frame A → B | Agents.slice cores A → B |
|---|---:|---:|---:|---:|
| Indoor | 1 | 18.18 → 14.33 | 18.01 → 15.48 | 26.8 → 23.9 |
| Indoor | 2 | 21.73 → 20.14 | 22.42 → 22.03 | 30.5 → 22.5 |
| Indoor | 3 | 18.99 → 20.43 | 20.17 → 22.23 | 30.8 → 29.8 |
| Exit | 1 | 11.57 → 18.65 | 10.28 → 19.05 | 12.2 → 30.2 |
| Exit | 2 | 9.45 → 17.66 | 8.12 → 17.30 | 11.3 → 27.6 |
| Exit | 3 | 17.63 → 15.32 | 16.71 → 14.75 | 28.7 → 31.1 |

Values are medians of each run's three samples. Other GPU clients varied between one and three in the before/after snapshots. The loaded-host results do not establish a whole-frame improvement: CPU load and render time changed substantially between variants. Three-second CPU-clock samples estimate `cull_doodads` self CPU indoors at 1.64/2.07/1.74 → 0.49/0.83/0.57 ms and at the exit at 1.66/0.96/1.78 → 0.78/0.65/0.69 ms. These are approximate sample-share × main-CPU estimates, not measured total savings; index work can be inlined into that symbol.

All three pairs produced identical in-tree visibility and effective shadow-mode receipts for **16,691 real doodads per pose**. First-pair 1080p screenshots, inspected side by side, showed no obvious missing scenery; they do not prove full motion or pixel identity. Synthetic tests additionally cover movement across grid and fade boundaries, far spawns, and more than 64 placements. Evidence: `data/diagnostics/fps-120-linux-grid-{before,after}-{1,2,3}/`, `data/diagnostics/fps-120-linux-grid-comparison/`, and `scripts/tests/scenery_visibility_compare.py`. A fresh check against current master remains required.

A later 499 Hz CPU-clock profile on `05ae361ae` found `std::thread::current` at 4.41%/4.52% of main CPU indoors/at the exit, plus `ensure_main_thread` at 3.84%/3.88%. This differs from the earlier cycle-weighted estimate; neither attributes the call sites reliably. Evidence: `data/diagnostics/fps-120-linux-2026-10-31-cage-profile-hires/`.

## Linux Xvfb diagnostic (2026-10-31)

On agent-server, engine `93ac8d4b5` was built in the release profile with shared-protocol `5fe2ff2` to match a private server binary from the `game-server-neltharus-current` checkout. That checkout was at `82499270`; the binary's source revision was not independently established. The Windows receipt fixture ran with the Forever skin, an NVIDIA RTX 5060 Ti and a 1920×1080 Xvfb X11 surface. Each row is three 300-frame samples after 8,059 objects loaded with zero reported failures. Xvfb is not a native Wayland or Cage measurement.

| Pose | FPS, three samples | Mean main-thread CPU time/frame |
|---|---|---|
| Indoor | 9.40 / 9.52 / 9.34 | 23.16 / 21.78 / 21.50 ms |
| Stockade exit | 11.93 / 16.02 / 17.80 | 16.92 / 12.48 / 10.45 ms |
| Indoor repeat | 8.04 / 11.55 / 12.49 | 23.18 / 19.42 / 17.82 ms |

Two other Godot clients used about 4 GiB of the 8 GiB GPU before and after the first two poses; a third was present after the repeat. GPU contention during the samples was not recorded. These numbers do not isolate rendering from Xvfb presentation or host contention and do not establish the native Wayland FPS. GPU timestamp evidence is still pending. Xvfb startup reported a mailbox-to-enabled VSync fallback; the fixture later reported its requested disabled mode, which does not establish the actual Vulkan present mode.

A separate Cage attempt used the release client with Vulkan and failed the 1920×1080 fixture check before world entry. It also logged that disabled VSync was unavailable and fell back to enabled. It provides no FPS measurement. Evidence: `data/diagnostics/fps-120-linux-2026-10-31-xvfb-frozen/` and `data/diagnostics/fps-120-linux-2026-10-31-retry1/`.

## Windows exact-revision comparison (2026-10-31)

Four Windows release builds were measured consecutively in one desktop session at 1920×1080 with the Forever skin. Each pose used three 300-frame samples after world loading settled; the indoor view was repeated. The exit screenshot looks down the Stockade stairs and does not establish a view of outdoor content.

| Revision | Indoor FPS | Stockade exit FPS | Indoor repeat FPS |
|---|---|---|---|
| `d23d8d8f6` — before split traversal | 136.38 / 136.62 / 130.52 | 166.74 / 157.85 / 164.77 | 132.53 / 136.84 / 129.59 |
| `4b04d5dcb` — split traversal | 130.91 / 137.57 / 130.44 | 167.25 / 165.77 / 176.39 | 126.61 / 136.25 / 139.00 |
| `260b3b651` — master with split traversal and particle RD cache | 140.17 / 148.39 / 143.20 | 178.06 / 172.21 / 168.84 | 148.45 / 149.37 / 145.01 |
| `f4c272add` — other-WMO admission prototype | 140.24 / 139.10 / 140.02 | 171.43 / 169.24 / 178.77 | 145.47 / 139.28 / 144.25 |

The WoW process was absent before and after every run. During the indoor samples, median GPU utilization was 37% / 37% / 36% / 38% and GPU memory was 3,878 / 3,885 / 3,886 / 3,886 MiB, respectively. At the exit these were 40% / 39% / 39% / 39% and 3,885 / 3,885 / 3,879 / 3,886 MiB. The first three builds have identical WMO batch path, tree-visibility and shadow-mode receipts at each pose: 2,990 camera-mode visible batches indoors and 2,983 at the exit, from 4,597 total. The prototype has 727 / 723 camera-mode visible and 2,227 / 2,224 shadow-only batches. All placement receipts match at 16,816 rows. Tree visibility does not prove GPU frustum submission. The split change added no visible groups at these poses, and neither split nor the particle-cache master shows the earlier large FPS drop.

**Decision:** Drop the unlanded other-WMO prototype. At these poses it reduced draw calls but produced no measured FPS gain over master: median FPS was 140.02 versus 143.20 indoors and 171.43 versus 172.21 at the exit. The measured `Culling` step rose from a median 1.548 to 1.727 ms indoors and from 1.416 to 1.596 ms at the exit. The builds also differ in other code, so this comparison does not prove that WMO admission alone caused the difference. The prototype evaluates outdoor admission per WMO batch on each culling pass before its state-change check; it is not a candidate to land on these results. The inspected screenshots at the two poses show no obvious missing content, but do not prove pixel identity, all doorway views or shadow equivalence.

An earlier prototype capture measured only 66–69 FPS indoors and 74–80 at the exit, but WoW was open and sampled GPU memory was near 9 GiB. The earlier 137–139 FPS portal-only capture had no WoW window and sampled about 3.5 GiB. This load difference confounds that comparison; it does not prove a cause. No user applications were closed. Evidence: `data/diagnostics/fps-120-2026-10-30/windows-qualification-{before-split-exact,split-exact,master-exact,candidate-exact}/`, `windows-exact-comparison.json`, and `windows-qualification-particle-split/`.

## Windows fat-LTO trial (2026-10-30)

A Windows release build with `lto = "fat"` and `codegen-units = 1` was compared at 1080p with the default release profile, both including the UI-errors sync change. Three 300-frame samples were 121.17/121.18/120.34 FPS indoors and 168.29/165.58/179.00 at the exit with the default profile; fat LTO produced 122.06/123.17/120.09 and 174.09/170.31/167.51. Median gains were 0.89 and 2.02 FPS, within run-to-run spread. Placements had matching paths and sources but differed in height, and draw counts differed, so the comparison does not isolate LTO. The profile change forced dependency rebuilds and took 1,110.65 seconds; the 137-second default-profile UI build was incremental and is not a cold-build comparison.

**Decision:** Do not adopt fat LTO now. Retry only after structural rendering fixes if frame-time margins remain thin. Evidence: `data/diagnostics/fps-120-2026-10-30/windows-qualification-ui/`, `windows-qualification-lto/`, and `landing/windows-lto/`.

## Linux 120 FPS status and remaining CPU costs (2026-10-31)

The target remains 120 FPS at both Stormwind poses at 1080p. The static scenery grid, NPC material animation LOD, and disabling Godot's unused viewport physics picker have landed. The existing explicit unit-picking rays remain active. The picking fixture passed unit selection, wall occlusion, a direct physics ray, and a Control click. Three loaded A/B pairs showed fewer sampled broad-phase segment-cull stacks in all six pose comparisons (indoor 11→7, 15→11, 15→13; exit 18→8, 19→12, 11→4); 1,304–2,040 samples per run make those small counts noisy. Frame time did not establish a gain under varying shared GPU and host load. Raw evidence: `data/diagnostics/fps-120-linux-picking-{before,after}-{1,2,3}/`.

An eight-second CPU-clock profile after the grid and material changes, but before the picking change, identifies the next costs. It used a frame-pointer release extension and a **non-shipped, older symbolized Godot runtime**, with shared GPU and host contention; its shutdown logged skeleton disconnect and render-device finalization errors. It is attribution evidence, not a shipped-runtime FPS qualification. The indoor render thread previously measured about 8 ms CPU per frame in a different loaded sample; do not add overlapping thread times or assume that value still holds.

1. **Render thread — render-list and draw submission:** 860 of 2,483 indoor render-thread samples include `_render_list`; 222 include vertex-array binding and 211 include Vulkan vertex-buffer binding. These counts overlap. Reducing actual submitted surfaces and state changes, not merely scene nodes, is the leading structural opportunity.
2. **Render thread — material uniform updates:** 68 of those samples include `_update_queued_materials` and 63 include `update_parameters_uniform_set`; these overlap. Identify the changing materials and their causes before changing shader or material sharing.
3. **Main thread — scene transforms, scenery cull, and animation:** top sampled self functions include `Node3D::_propagate_transform_changed`, `cull_doodads`, transform notification flushing, Godot FFI thread checks, and M2 rotation/position sampling. The scenery and material changes have not yet been isolated in a quiet shipped-runtime comparison.
4. **Physics:** the separate Godot viewport ray was removed. The remaining explicit selection, camera, and collision rays still need attribution before further changes.

The exit render profile similarly contains 826/2,435 samples in `_render_list` and 55/2,435 in `_update_queued_materials`. The fixture reports 3,632–3,635 indoor draws; it does not classify these by pass or material. See [client performance techniques](client-performance-techniques.md) for source-backed portal-window admission, compatible-surface consolidation, and shared rigid-instance candidates; none is yet proven to reduce these particular submissions.

For uniform updates, the exit main-thread stacks include both `WaterMaterials::sample_clock` → `LiquidSurface::set_time` and `SceneryFade::set_opacity`. Every liquid surface receives the same clock but writes its own `animation_time_ms` each frame (`godot/rust/src/terrain/water.rs`). A shared global **float** is a candidate: Godot's scalar-global path marks a shared buffer dirty, whereas its global-texture path queues dependent materials (`servers/rendering/renderer_rd/storage_rd/material_storage.cpp`). Per-material animated texture frames must still update when they change. Measure the affected liquid count and rendered impact first; existing water pixel and clock tests read the current material parameter and would need an equivalent observable assertion. Per-instance scenery opacity is a separate candidate with fade, shared-material and shadow behavior to preserve. Neither candidate has a measured A/B.

Evidence and per-thread reports: `data/diagnostics/fps-120-linux-2026-10-31-physics-dwarf/`.

### Shipped master baseline under load

At master `4c9584c99`, a release extension and the checksum-verified pinned `4.7.2-pr123946-pr123546-pr123391-matlist-bonepose` template ran at 1920×1080 in Cage with Forever. Each pose used three 300-frame samples; the private server used `392a3ccd74` / shared protocol `cff29ac`. Both clients printed their completion marker and exited cleanly. GPU and host were shared. `schedstat` values are interpolated across one-second observations; the main and render threads overlap and their CPU times must not be added.

| Pose | FPS, three samples | Main CPU ms/frame | Render CPU ms/frame, estimated |
|---|---|---|---|
| Indoor | 40.90 / 19.15 / 15.88 | 15.49 / 24.61 / 24.23 | 17.14 / 29.57 / 29.79 |
| Exit | 24.80 / 21.39 / 21.14 | 20.36 / 17.27 / 17.37 | 20.82 / 17.64 / 17.78 |

One-minute host load during the samples was 32–47 indoors and 52–59 at the exit. The morning query-free baseline had indoor 57.31 / 57.99 / 54.46 FPS and exit 46.90 / 70.74 / 74.15 FPS, with load 14–23; the server and engine revisions also changed. These loaded runs do not establish a regression or improvement. Evidence, GPU process samples and receipts: `data/diagnostics/fps-120-linux-master-4c-shipped/` and `data/diagnostics/fps-120-linux-2026-10-31-cage-query-free/`.

Within `GameClient.process` wall-time spans, the indoor shares across the three samples were Culling 29–31%, World units 10–12%, World hover 9–11%, Spell visuals 9%, and World lighting 6%. At the exit they were 27%, 11–12%, 9–10%, 9%, and 6–7%, respectively. These are wall-time shares under load, not CPU attribution; node callbacks overlap the client span. The shipped Godot and extension are stripped, so this capture cannot name render-thread hot functions. The older symbolized profile above is a separate attribution, not proof of the exact shipped build. Culling is the largest measured client step; whether its WMO portal work, doodads, particles, or unit LOD dominates still needs current-build attribution.

### Batched shipped master run under a limited quiet window

The same `4c9584c99` release extension and checksum-verified pinned Godot template ran in six independent clients, alternating the indoor and exit poses three times. Each client recorded three 300-frame samples at 1080p, Forever. The admission window prevented new builds but did not stop existing work or reserve the GPU. The batch took 6m14s; the window was cleared when it ended. At launches, one-minute load was 21.96 / 21.75 / 14.34 indoors and 22.97 / 16.57 / 12.84 at the exit. GPU samples showed 2–4 non-Cage graphics processes including this client.

| Pose | Median FPS for each of three launches | Main CPU ms/frame, sample range | Render CPU ms/frame, estimated range |
|---|---|---|---|
| Indoor | 32.92 / 50.94 / 51.63 | 8.65–19.86 | 7.70–21.69 |
| Exit | 83.70 / 71.12 / 88.04 | 6.32–8.58 | 5.39–7.74 |

Across the nine samples per pose, the median wall-time shares within `GameClient.process` were Culling 31.7% / 29.8%, World hover 11.5% / 13.2%, World units 9.2% / 8.1%, Spell visuals 8.9% / 9.6%, and World lighting 6.5% / 7.9%, indoor / exit. These spans are not isolated CPU time; render-thread and main-thread times overlap. The scene remains below 120 FPS. Changes in load, GPU sharing, engine, and server make the morning baseline unsuitable for a causal comparison. The shipped binaries are stripped, so the prior symbolized profile cannot be treated as exact current-build attribution. Evidence: `data/diagnostics/fps-120-linux-master-4c-quiet/`.

A concrete culling candidate at this revision is duplicate portal work: `TerrainObjects::cull_wmos` requests `exterior_frusta` and then `visible_groups`; for an interior camera, `visible_groups` calls `exterior_frusta` again. This performs the exterior traversal twice and interior-group lookup three times for that WMO. Computing the visible groups and exterior windows together could remove the duplicate while retaining per-frame updates. Its share of the measured Culling step and its impact are not established. Any change needs portal/window behavior tests and matching real-scenery visibility and shadow receipts.

### Portal deduplication and Culling breakdown

The duplicate WMO lookup and exterior traversal were combined in `3e2ba86af`, with a real Neltharus interior-window assertion in `f33c86310`. Three loaded before/after release pairs on pinned Godot matched 16,691 scenery and 4,597 WMO batch visibility and shadow records at each Stormwind pose. Median Culling share of `GameClient.process` by pair was 33.8→31.3%, 30.4→30.1%, and 31.8→29.7% indoors; 31.3→27.4%, 28.2→28.9%, and 27.7→27.9% at the exit. Variable host load and GPU sharing prevent a causal FPS conclusion. Evidence: `data/diagnostics/fps-120-linux-portal-{before,after}-{1,2,3}/`.

A separate release instrumentation build sampled each part of the entire Culling wall span every 16 frames. Median indoor total was 2.015 ms: particles 1.005 ms, doodads 0.669 ms, WMO 0.266 ms, terrain 0.099 ms and unit animation LOD 0.063 ms. Median exit total was 3.486 ms: particles 1.365 ms, doodads 1.165 ms, WMO 0.310 ms, terrain 0.171 ms and units 0.111 ms. Component medians do not necessarily sum to the total median; the poses ran under different loads. Evidence: `data/diagnostics/fps-120-linux-portal-cullwhole/`.

A more intrusive per-placement probe measured 1,718 indoor and 1,701 exit portal-window box tests in the median sampled frame; their combined direct test timers were about 0.056 and 0.053 ms respectively, including instrumentation and possible scheduling delays. WMO batch visibility calls were zero in those sampled stationary frames. At the full-span scene snapshots, 52 indoor and 19 exit terrain emitters were updated out of 3,392 placed emitters. Terrain emitters already require positive opacity and a view-frustum intersection; units also use a frustum test. Game-object emitter visibility and counts were not measured. Evidence: `data/diagnostics/fps-120-linux-portal-culldetail/`.

### Liquid clock and draw identities

The global liquid clock landed as `99d4f7c4c` / `90e914106`. Pinned Vulkan fixtures passed the one-hour clock wrap and water, eight other liquid, and borrowed-water pixel checks. Three loaded, interleaved A/B pairs used the same older non-shipped symbolized Godot and matched before/after release builds. FPS varied substantially with contention, so the runs do not establish a frame-time gain. Evidence: `data/diagnostics/fps-120-liquid-fixtures2/` and `data/diagnostics/fps-120-linux-liquid-{before,after}-{1,2,3}/`.

A subsequent one-frame Forward+ draw trace used an older instrumented Godot in **safe**, not the shipped separate-thread, render mode. It found 2,425 color and 1,057 shadow submissions indoors, and 1,954 color and 792 shadow submissions at the exit. Exact same-mesh/material/state, non-skinned doodad color repetitions involved 46 draws in 10 groups indoors and 45 in 12 groups at the exit. Their mathematical maximum reductions are 36 and 33 draws, before visibility, fade, animation, and shadow constraints. Skinned repetitions are not proof of rigid eligibility. Shadow repetitions may include different cascades, not distinct instances. Instancing is not justified by this census (lead decision); no FPS gain is claimed. Full per-pass groups and same-process material-signature matching: `data/diagnostics/fps-120-linux-draw-census/`.

## World ribbon cost (2026-11-01)

At the indoor pose, one private server ran four 300-frame Forever samples in before/after/before/after order. Matching builds differed by world-ribbon placement and the dynamic mesh optimization; both used Linux thread CPU clocks around the ribbon update and geometry upload. Total ribbon CPU was 0.1366/0.0837/0.0693/0.0584 ms per frame; the uploads within it were 0.0877/0.0504/0.0457/0.0350 ms. The before runs had one visible spell ribbon. The after runs had that same spell ribbon plus two portal-hidden WMO doodad ribbons; neither world ribbon was updated, so measured world-ribbon CPU was zero. Sampled render CPU was 13.45/12.72/5.43/9.38 ms per frame; host contention and render-server synchronization prevent attributing whole-frame differences to ribbons.

An active equipment check used Prynne's replicated main-hand model 148554, selecting its authored animation 144 in the fixture because the idle track disables emission. One of two equipped ribbon nodes was visible. After dynamic buffer updates replaced per-frame surface rebuilds and unchanged material writes, two 180-frame samples measured 0.0199 and 0.0978 ms/frame world-ribbon thread CPU, including 0.0096 and 0.0448 ms/frame for all ribbon uploads. These are separate runs at a second location, not a controlled before/after claim. The surrounding world reported 96 missing asset receipts; they do not establish a clean scene. Fixture and logs: `data/diagnostics/m2-ribbons-world-2026-11-01/`; Forever capture: `/syncthing/AgentShared/2026-11-01/m2-ribbons-world/npc-prynne.png`.

## Culling and foot IK regression (2026-11-06)

The 120 FPS gate failed on a quiet Windows desktop on 2026-11-06: 91 FPS median (10.93 ms) at the indoor pose, against 140–151 FPS on 2026-10-31. The per-step receipt named two steps: Culling 4.34 ms (1.548 ms on 10-31) and Foot IK 2.12 ms (the system did not exist on 10-31). Both are CPU-side, so the relative signal was measured on a Linux release library (`/proc/<pid>/maps` checked per run) with the same pose, Forever skin and 1920x1080, in paired A/B runs whose host load is recorded.

The Culling regression is `d5f97ee2a` ("Reject remote units outside portal visibility from the camera, keeping their shadows", 2026-11-01, not an ancestor of the 10-31 qualification commit). It added `WorldUnits::cull_outdoor`, which reads `unit_world_box` for every unit every frame; `mesh_bounds` walks the model's mesh children through the Godot API, which cost 6.90 ms of the 10.37 ms Culling step for 53 units. Admission flips were rare (0.22–0.28 per frame), so the box read itself, not the shadow refresh, was the cost. The fix reads the merged model bounds when the visual (and its mount) is attached, and again after a sheath change reparents the model's equipment meshes, then places the cached model-space box with the current transform.

The Foot IK cost is `605a63d49`/`ff5df7b97` (2026-11-05, foot IK plus ground draping, also absent from the 10-31 commit). It solved every unit within 45 yd each frame, including units whose animation LOD had frozen their pose, and each solve scanned every spawned doodad (16,691 in Stormwind) for the visible surface under a foot. The fix skips a unit whose animation did not write its pose this frame (the skeleton still holds the previous solve), indexes doodads by the 8-yard column cells their bounds cover, and reuses the collision floor the surface query already read instead of reading it again for the snapshot.

| Pose, Linux release, same client | Run | Load 1 min | Client process ms | Culling ms | Foot IK ms |
|---|---|---:|---:|---:|---:|
| master `fdf8fefa6` | a1 | 66.0 | 26.74 | 10.70 | 6.26 |
| master `fdf8fefa6` | a2 | 63.9 | 17.11 | 7.17 | 3.65 |
| culling + foot IK fix | b1 | 129.9 | 15.46 | 4.27 | 0.47 |
| culling + foot IK fix | b2 | 35.8 | 7.04 | 1.92 | 0.25 |

Each value is the median of a 25 s idle segment at the pose. Normalised by the client's own process time (the load proxy), Culling fell from 0.400/0.419 to 0.276/0.273 ms per client-ms and Foot IK from 0.234/0.213 to 0.030/0.036. With the fix a profiled idle segment (`b3`, client 7.57 ms) puts Culling at 1.94 ms: particles 1.15, doodads 0.48, and terrain, units and WMO below the 0.3 ms print threshold. Those two components match the pre-regression breakdown above, so the remaining Culling cost is not a further regression.

No visual change: the scenery receipt records every spawned placement's in-tree visibility and each mesh's visibility and shadow mode. Master and the fixed build at this pose matched **16,691 of 16,691 placements, 0 mismatched**; two runs of one build alone differed by 32 and 5 placements, so that is below the run-to-run floor. Screenshots cannot resolve the difference across client starts: identical builds landed in two different world-light states (57.9% of pixels differed in one same-build pair, 13.1% in the cross-build pair). For foot IK the offline `foot_ik_ground_drape.gd` fixture still puts both feet at gaps 0.000 on the stair tread, and its rug and step probes still find render surfaces 0.021 and 0.577 yd above the collision floor.

Evidence: `data/diagnostics/fps-regressions-2026-11-06/culling/` (`summary.json`, `a*.{log,png,receipt.json,maps}`, `b*.{log,png,receipt.json,maps}`, `compare.py`, `run-client.sh`), the foot IK fixture captures in `data/diagnostics/fps-regressions-2026-11-06/foot-ik/`, and the 960 px Forever captures in `/syncthing/AgentShared/2026-11-06/fps-regressions/`. The Windows re-measurement of the gate is the lead's.

## Dazar'alor stair foot IK and body proportions (2026-11-13)

VERIFIED, FIRST-FIX ROOT CAUSE: At the reported Forever preview pose on map 1642, the foot-chain pelvis (bone 2) is not an ancestor of the M2 Head bone (bone 40). The old -0.397 yd pelvis-branch offset moved the pelvis but not the head, making pelvis-to-head length 1.281 yd instead of the 0.891 yd bind length.

VERIFIED, FIRST FIX (`886e6b5c1`): The solver moved the visual skeleton root, solved both legs and refined the shared offset from average foot gaps. The unit node, collision capsule and server position stayed unchanged.

VERIFIED, FIRST-FIX MEASUREMENTS: The initial gap was -0.126 yd / 11.6 px back and 12.8 px front. The first correction reduced it to -0.051 yd and +0.051 yd (4.6–5.2 px); pelvis-to-head remained 0.885 yd. The pelvis-to-foot changes from flat were 0.143 yd and 0.022 yd, with the larger only 0.007 yd inside the original 0.15 yd fixture gate.

### Per-foot stair contact follow-up (2026-11-13; corrected)

VERIFIED, RETRACTION: The earlier 0.000 yd / 0.0 px values compared the foot attachment pivot with its target; they did not measure the rendered sole. The earlier claim that those values proved sole contact is withdrawn.

VERIFIED, ROOT CAUSE: M2 attachment bones 178/177 have no skin-weighted vertices; the visible feet are weighted to bones 26/25 and their toe bones. The first normal solve rotated only the unweighted attachment bones, so the actual toes remained pitched and below the tread.

VERIFIED, FIX: The rig now finds each foot's nearest skin-weighted bone and aligns that bone to the sampled tread normal while preserving the attachment endpoint. It derives the attachment target height from the lowest M2 skin vertices in that foot's subtree. Each foot keeps its own rendered-surface sample, and the shared skeleton offset follows the larger required downward correction. The knee cap remains 50 degrees.

VERIFIED, MEASUREMENTS: In the release `footik_stairs_sink` fixture, the skinned toes are 0.0016 yd above their treads (0.15–0.17 px); the heels are 0.0048 yd above (0.43–0.50 px). No toe penetrates the tread, and no heel floats more than 1 px. These values hold in front, back and side views. The sole normals have dot 1.000 with the tread normals. The tread span is 0.279 yd; the upper-foot leg change is 0.269 yd against a 0.299 yd step-aware limit, and the lower-foot change is 0.000 yd. Pelvis-to-head length is 0.885 yd in stair and flat views, 0.006 yd below the 0.891 yd bind length. The shared root offset is -0.383 yd.

VERIFIED, GOOD-STANCE CONTROL: The new back capture has FFmpeg SSIM 1.000000 against `/syncthing/AgentShared/2026-11-13/user/stairs-feet-good.png`; the bent-knee, upright two-tread stance is preserved.

VERIFIED, TEST: `footik_stairs_sink` passes in all three views, and `footik_dazaralor` passes as the fold regression. Targeted tests pass: 12 core foot-IK tests and 7 Godot foot-IK tests. The local release extension build exits 0. The reported stair point remains WMO-supported with unresolved placement/group IDs; do not infer an exact placement from the neighboring flat-control placement.

Evidence: corrected 1280×720 captures, front/back/side 3× sole crops, per-foot yard/pixel measurements and verification logs are under `/syncthing/AgentShared/2026-11-13/stairs-feet-contact/`. Sources: [Godot foot IK](../../../godot/rust/src/foot_ik.rs), [M2 model adapter](../../../godot/rust/src/animation/mod.rs), [stairs fixture](../../../godot/tests/foot_ik_ground_drape.gd).

## Render thread and WMO draws (2026-11-06)

The Windows receipt for `71621ba9d` (84.1 FPS) spent about 7 ms per frame outside every
client step. A Linux profile at the canonical pose (symbolized `lto=none` build of the
pinned Godot, release extension, 3030 draw calls, 441 of them shadow) splits the frame
across two CPU-bound threads, with the GPU at 3.1 ms:

| Thread | CPU ms/frame | Largest costs |
|---|---|---|
| main | 8.6 (client 5.1) | `Skeleton3D` deferred updates, transform propagation, label reshaping |
| render (`WorkerThread 0`) | 8.1 | draw recording plus `RenderingDeviceGraph` translation about 50%, M2 material uniform re-uploads 9%, GDScript compositor callbacks 6% |

Draw submission scales with draw calls, and WMO group batches were nearly all of them:
one `MeshInstance3D` and `ShaderMaterial` per MOBA batch, 333 visible groups.

- **Exterior batch merge** (`wmo/merge.rs`). Batches within a group never share a material
  (Stormwind magic district: 186 groups, 864 batches, 101 materials), so the merge is
  across groups. Opaque batches of exterior groups in the portal graph merge when every
  material input matches (material, exterior lighting, shadow casting, vertex colour and
  UV streams) and they fall in the same 256-yard cell; blended batches keep their draw
  order and interior groups keep exact portal culling. Portal traversal starts from every
  exterior group, so they are drawn together; `cull_wmos` shows a merged node while any
  of its groups is drawn. Canonical pose: 3030 -> 2671 draw calls, shadow 441 -> 327,
  GPU 3.09 -> 2.92 ms, same-pose capture SSIM 0.9988 (differences only in the clock text).
  Merged exterior batches are often outside the frustum already, so the draw saving is
  smaller than the node count suggests (magic district: 544 exterior nodes -> 189).
- **Nameplate theme overrides.** `add_theme_*_override` always notifies, and a Label then
  reshapes its text. Nameplates set font size and colour every frame; they now set them
  only when the style changes (the cast bar likewise).
- The "canvas free" entry in the render-thread profile is symbol aliasing: the stack is
  canvas `update_dirty_items` -> `update_dirty_resources` -> `_update_queued_materials`,
  about 24 M2 material updates per frame from animated texture matrices and colours.

Receipts now report `threads` (main and render CPU and wait per frame, read from both
thread clocks at each segment end; `godot/tests/thread_cpu_split.gd`) and the viewport's
render CPU and GPU time, so a Windows frame can be split into work and waiting.

## Water draws and the M2 alpha pass (2026-11-06)

A per-owner census (each owner hidden in turn, Godot's draw counters read before and after)
at the canonical pose after the WMO merge put ADT water first: about 670 of 2650 draws
came from about 740 MH2O chunk-layer instances over the canals. The canals sit behind the
walls but inside the frustum, and nothing occludes a transparent surface. Layers of one
LiquidType/LiquidObject in one 4x4-chunk block (about 133 yd) now share one mesh
(`terrain/water.rs`): 2650 -> 2045 draws, shadow draws unchanged at 327.

The proof capture (`water_coast_compare.gd`, Stormwind canal, clock frozen) first lost a
boat afloat in the canal. The cause was older: `4cd7bc671` (2026-11-05) premultiplied
BlendAdd with `premultiplied = gx_blend == 13 ? ALPHA : 1.0`. Godot's shader compiler
flags any `ALPHA` reference, including a read (`shader_compiler.cpp`), and
`uses_alpha_pass()` then sends the material to the transparent pass. The opaque
GxBlend 0/1 variants drop only the `ALPHA` write, so from that commit every opaque M2
batch drew back to front with no depth write and cast no shadow. A water surface sorted
after a boat blended over it, tree canopies showed their branches through the leaves,
and characters and doodads lost their shadows. The premultiply now reads
`color.a * scenery_opacity`; `m2_blend_pixels.gd` checks an opaque batch over a
later-sorted depth-less surface.

Restoring the opaque pass raises the canonical-pose draws (Linux, per owner, bug -> fix):
units 230 -> 541 (shadow 0 -> 311), doodads 353 -> 541 (shadow 0 -> 244); Forward+
always runs its opaque depth prepass, so opaque batches count twice. Total 2045 -> 2561,
shadow 327 -> 937. The 10-31 Windows receipt, taken before `4cd7bc671`, had 3822 draws
and a 6.7 ms p50. With the fix, the water merge changes no canal pixel (SSIM 0.99997;
the only differences are animated particles).

## Foot IK query cuts (2026-11-07)

The 120 FPS outdoor receipt for `8d0bea36d` puts Foot IK at 0.885 ms/frame at the Trade
District pose (0.310 indoors). Temporary counters in the client (removed before shipping)
measured what that step actually does at the pose on a Linux release library:

| Measure | Value at the pose |
|---|---|
| units in the 45 yd range | 6-8 per frame (100 iterated for the distance test) |
| feet, and so ground queries | 2 per unit, 13-17 per frame |
| `visible_surface` per foot | ~505 WMO group-boxes tested, ~6 doodad candidates, 0 cache hits |
| `collision_floor` per foot | ~100 WMO collision entries, ~183 M2 `LosTile` BVH queries, 1 physics ray |
| per-foot cost | collision floor ~55 µs, visible surface ~58 µs (contended host) |

The fix keeps the solve identical and removes work a foot does not need:

- **Still-foot reuse.** Each foot keeps the ground it last sampled, with the foot position
  and a ground epoch (parsed-terrain epoch, drawn-doodad/WMO epoch, game-object collision
  epoch; a transport deck moves without a replicated change, so its presence forces a
  query every frame). A foot that has not moved more than 1 mm horizontally and whose
  epoch holds reuses its sample. `foot_ik::reuses_ground` owns this rule and is unit
  tested.
- **Distance stride (INFERRED, not retail-verified).** Ground queries run every frame
  inside 12 yd, every other frame inside 25 yd, every third frame beyond, per unit, so
  distant units do not all query on one frame. The retail client names no foot IK in the
  surveyed images while it does have a per-instance animation LOD and `animFrameSkipLOD`
  ("animations will skip frames at distance"), so the distance cadence is retail-consistent
  rather than retail-proven; `FOOT_IK_NEAR_QUERY_RANGE`/`FOOT_IK_MID_QUERY_RANGE` in
  `world.rs` are the retune points and the comment carries the retirement condition. The
  solve, blend and pelvis offset still run every frame, so a reused sample never pops.
- **Indexed WMO groups.** Drawn WMO groups are bucketed by the 8-yard cells their bounds
  cover, like doodads, instead of scanning every spawned group box per column query
  (~505 -> ~32 tests per foot at this pose).
- **No game-object ray when nothing can answer it.** The broadphase of the game-object
  floor ray costs more than the terrain lookups, so it is skipped while no spawned object
  has collision enabled on that layer.

Paired Linux release A/B at the pose (idle, 20 s systems segment, host load recorded; the
host was shared, so wall-clock medians are normalised by the client's own process time):

| Build | Load 1 min | Client process ms | Foot IK ms | Foot IK / client ms |
|---|---:|---:|---:|---:|
| master `895f9899d` | 110.8 | 15.16 | 3.364 | 0.222 |
| query stride + WMO index + GO ray skip | 68.6 | 9.85 | 1.007 | 0.102 |
| master `895f9899d` | 42.3 | 7.20 | 1.690 | 0.235 |
| query stride + WMO index + GO ray skip | 52.1 | 5.22 | 0.542 | 0.104 |
| master `895f9899d` | 36.4 | 5.80 | 1.563 | 0.269 |
| plus still-foot reuse | 45.4 | 4.20 | 0.351 | 0.084 |

The last pair was taken back to back at similar host load: Foot IK falls 1.563 -> 0.351 ms
(4.5x), and its share of a client frame 0.269 -> 0.084 (3.2x). The earlier rows separate the
two stages; their absolute millisecond figures are not comparable across rows because the
host load moved, so the share of client time is the load-independent part. `perf stat instructions:u` per frame was attempted
and discarded: the counters attached to the Godot thread covered windows of 10-450 ms
instead of the 15-20 s segment, so the per-frame counts were unusable.

Visual proof uses the offline `foot_ik_ground_drape.gd` fixture, whose captures are
deterministic (paused character, frozen clock): master and the branch produce
**pixel-identical** stand-before, stand-after and empty-stairs frames (0 differing pixels
of 921,600). Live screenshots cannot separate builds here, as before: two runs of one build
differed by 84k-169k pixels, more than the 158k of a cross-build pair.

Evidence: `/syncthing/AgentShared/2026-11-06/fps-foot-ik/`
(`stairs-stand-{before,after}-{master,branch}.jpg`, `stairs-empty-master.jpg`),
`data/diagnostics/fps-120-close-2026-11-06/foot-ik/`. Windows re-measurement is the lead's.

## Particle workers: measured and dropped (2026-11-08)

Doodad M2 particle emitters were simulated on a global rayon pool (one deterministic
random stream per emitter; prepare and draw stayed on the main thread). The Windows
receipt for that branch (`c8b54d959`, not merged) fell from 257/222 FPS median
(indoor/outdoor, reference `6479eb327`) to 175/174. Main-thread CPU rose 3.6-3.8 ->
5.6-5.7 ms and render-thread CPU by 1.3-1.4 ms.

- **The ceiling was small.** On master the whole `cull.particles` span costs 0.24 ms
  outdoors and 0.34 ms indoors on the Windows release build, so a pool can save at most
  about 0.3 ms.
- **The pool cost more than that.** Spans that never run on the pool also slowed:
  `cull.unit_animation_lod` 0.062 -> 0.387 ms, and the render thread. A 24-thread pool
  woken every frame competes with the main and render threads (INFERRED; no OS trace).
- **Linux debug A/Bs cannot show this.** Main-thread instruction counts on the loaded
  Linux host moved by less than their noise and do not see Windows scheduling.

Rule taken from it: do not move sub-millisecond per-frame work to a worker pool. The
doodad admission test (`cull.doodads`, 0.18-0.20 ms on Windows) stays on the main thread
for the same reason. Evidence: `data/diagnostics/fps-receipt-c8b54d959-2026-11-08/README.md`.

## Occlusion culling from WMO exterior shells (2026-11-08)

Portal culling hides a WMO's interior groups behind its own walls, not behind other WMOs.
At the outdoor pose 167 interior batches of distant districts (sw_keep, sw_oldtown) passed
their doorways but sat behind nearer buildings: hiding them removed about 170 draw calls
and changed no pixel beyond the noise of moving units and water. A census by hiding each
owner in turn (Linux, master `691751cf9`, 2460 draws) put WMO groups at about 830 draws,
units 380, WMO doodads 290, ADT doodads 270. Doodads are already auto-instanced by the
Forward+ renderer (1005 visible surfaces cost 661 draws), so instancing them would gain little.

`wmo/occluder.rs` gives each WMO of at least 100 yd one `ArrayOccluder3D` built from the drawn opaque batches
(MOMT blend mode 0) of its EXTERIOR (MOGP `0x8`) groups. Interior groups, so rooms and
dungeons, and alpha-keyed or blended batches never occlude. `project.godot` turns occlusion
culling on with 128 rays per thread and Low BVH build quality.

- **Settings must be in the project.** Setting `Viewport.use_occlusion_culling` at runtime
  culled nothing; the project setting has to be on at startup.
- **Ray count.** The buffer has rays x logical cores pixels (3072 on the 24-core desktop).
  Linux outdoor, instructions per frame: render 18.5 -> 13.4 Minstr at 128, 256 or 512 rays;
  whole-process cost +4.2 (128), +10.9 (256), +24 (512) Minstr on the worker threads.
- **BVH rebuilds.** Adding or removing one WMO occluder, as streaming does, rebuilds the
  BVH inside the viewport render. At High build quality the measured render CPU after the
  change reached 20-60 ms (no-occluder control: at most 11 ms); at Low the frame time after
  a change stayed near the control (median of the 10-frame maxima 23.3 vs 21.4 ms, loaded
  Linux host) with the same culled draws. Keeping only triangles of at least 8 yd2 cut the
  occluder to 20% of its triangles but culled fewer draws and stalled more than Low quality.
- **Only large shells.** Each occluder added or removed costs one rebuild, and a rebuild
  for many changes in one frame costs about as much as for one. Of the 61 Stormwind WMO
  occluders, the 18 whose bounding box spans at least 100 yd hold 84% of the triangles and
  cull the same draws at eight views (outdoor and indoor, within 24 draws), so only those get
  one: 70% fewer rebuilds while streaming. Applying changes one per N frames spread the
  same rebuilds (more total stall than applying them together) and was not adopted.
- **Linux A/B** (master `3fc8727cb` against branch, bench-adcb9dd81): outdoor draws 2450 ->
  1464, render thread 18.3-18.5 -> 13.5-13.7 Minstr/frame; indoor draws 1668 -> 1114, render
  17.7 -> 14.6-15.4. Main thread unchanged where frame rates match.
- **Visual checks.** Occluders shown, hidden and shown again at four yaws per pose with a
  3072-pixel buffer (96 rays on the 32-core host): every stable difference was animated
  water, flames, critters or moving units. Neltharus and Halls of Infusion captures match
  master (interior groups never occlude).

Evidence: `data/diagnostics/fps-120-close-2026-11-06/profile/occ-*`, `occimpl-*`,
`occr-*`; captures in `/syncthing/AgentShared/2026-11-08/fps-120-close/walls-regression/`.

## Native indoor profile and doodad admission (2026-11-19)

VERIFIED: The Linux diagnostic used `c103f462c` (master at task start), the pinned Godot 4.7.2 release template with an opt-level-2 native dev extension, NVIDIA RTX 5060 Ti Vulkan via private Xvfb, and a fresh private server/account. The Forever view was 1920×1080. The character was at WoW `(-8785.9, 820.7, 97.64041)` after ground snap, with yaw `0`, pitch `-0.35`, a requested orbit of 15 yd and the clock fixed at noon. All 8,059 scenery placements settled without failures. The extracted-only client reported the same three missing replicated game-object model receipts on A, B and C: `195429.m2`, `197028.m2` and `452147.m2`. The Vulkan runtime logged a mailbox-to-enabled VSync fallback. The fixture later reported the requested disabled setting, which does not confirm the effective present mode. This is not a Windows gate or a release-extension measurement.

VERIFIED: The 15-second `perf record --no-buildid-cache` sample contains 523 main-thread and 371 render-thread samples, zero lost. The largest named extension leaves were `cull_doodads` (15/523 main samples), `KeyedRotation::sample` (13/523) and `TerrainMaterials::cull_outdoor` (11/523, tied with `evaluate_vec3_track`). The stripped Godot runtime does not support a named render-CPU ranking. The master fixture's median of three system means was Culling 1.154 ms, Spell visuals 0.418 ms, World hover 0.312 ms and Foot IK 0.165 ms. Within Culling, particles were the largest of the three recorded subspans (0.433–0.513 ms across the three idle segment medians), ahead of doodads (0.298–0.367 ms) and terrain (0.128–0.159 ms). Outside `GameClient.process`, `WowAnimationPlayer.process` was 0.641 ms. In the GPU profile the largest named pass was opaque (median 1.476 ms; total 2.333 ms, canvas 0.284 ms, shadows 0.118 ms). The 15 own-PID CLI `performance` samples had median `frame_time_ms` 48.77 ms and median Godot FPS 23. Those sparse readings are not frame-interval percentiles. INFERRED: the sampled GPU time does not explain the full frame interval in this Linux capture. It does not establish a visual-neutral change to the opaque pass. Separate particle simulation from buffer publication and compositing before changing any of those paths.

VERIFIED: The existing scenery grid skipped short-range static placements at a still view; animated and long-range doodads still recalculated their admission. `cb3547fd8` reuses exact decisions until the camera position, frustum, shadow radius, placement set or WMO group visibility changes. The animation pass keeps the same deferred time, stride and owner ID. Native `wmo_doodads_flow.gd` exited zero. At Stormwind's Stockade entrance, it checks that the entrance effect holds its pose while culled and continues to animate after the view settles. It also checks material animation and emitters, and group and doodad culling inside the Stockade WMO.

VERIFIED: The first comparison was invalid. Between the baseline and candidate runs the landing of `461a66ace` changed the creature-display catalog from `model_top_z_milli` to `model_box_height`. The older client then failed to attach 47–48 NPC visuals and its draw count dropped. The follow-up diagnostics pin a private copy of `creature_display.sqlite.pre-461a66ace` through `GAME_ENGINE_CREATURE_DISPLAY_CACHE_PATH`. The benchmark must also confirm actual NPC models, not just an empty visual-load queue.

## Change-driven ADT masks (2026-11-19)

`TerrainMaterials::cull_outdoor` transformed and tested every loaded chunk on every frame, even though it already skipped uploading identical masks. `fe29eb880` reuses the previous result when the portal windows, interiors and terrain transform match and no tile was added. Outside a portal volume there is no geometry test: the mask admits all chunks. The mask still affects only the camera pass, not terrain shadows or collision.

VERIFIED: `terrain_portal_masks_follow_windows_interiors_and_world_transform` passed (1/1). It covers closed and open interiors, two exterior window directions, a terrain transform change and a return outdoors. In the initial same-position B→C diagnostic, readback of all nine applied 16×16 ADT masks matched byte for byte at yaw `0`, `+π/2` and `−π/2`. A live check of a newly streamed tile in an otherwise unchanged indoor view is still missing.

### Same-position diagnostics, not FPS qualification

VERIFIED: These are the first 300 measured idle frames of each completed run, in ms. Both sides of each pair used the same position, camera, light clock and profiler settings. `Draws` is a last-frame count. The cull columns show medians of logged spans, with a 0.040 ms logging threshold.

| Fix and run | Frame p50 / p95 / p99 | Doodad cull | Terrain cull | Draws | 1-min host load |
|---|---:|---:|---:|---:|---:|
| Doodads before: `pinned-A` | 91.120 / 129.408 / 214.627 | 0.702 | 0.172 | 1,107 | 45.22 |
| Doodads after: `compact-B` | 103.184 / 210.699 / 282.830 | 0.200 | 0.179 | 1,110 | 67.75 |
| Terrain before: `B-spans` | 55.331 / 114.697 / 128.751 | 0.128 | 0.200 | 1,016 | 31.35 |
| Terrain after: `C` | 54.800 / 117.555 / 155.426 | 0.110 | no spans ≥ 0.040 | 1,016 | 36.06 |

VERIFIED: The pinned doodad pair attached 48 and 50 NPC models at setup. Each first segment saw one new visual, and the baseline segment recorded rebuild-guard violations for material rebinds, mesh builds and shader material creation. All 16,816 placement and 1,797 WMO batch rows matched byte-for-byte. Doodad visibility/shadow rows (16,691 per view) matched at yaw `0` and `±π/2` after normalizing Godot-generated mesh IDs. The terrain pair matched these same static receipts and all 2,304 mask bytes per view but had 54 display-query errors on each side and no attached NPC models. With the compatible catalog, the first C retry timed out before the private server opened its socket; the second entered the world but did not pass fixture readiness before timeout. Neither produced frame percentiles. The Forever crops are in `/syncthing/AgentShared/2026-11-19/windows-120-fps/`.

INFERRED: The shorter doodad spans and absence of terrain spans over the logging threshold are consistent with the removed work. Host/GPU load and NPC populations were not controlled; no whole-frame speedup or bit-identical live frame is established. Windows 120 FPS is unverified. Run a quiet Windows release pair with compatible pinned data and the same import, graphics, camera and noon settings, including the Trade District pose for the full gate. Keep particle simulation, shadows and graphics quality unchanged until a matching profile identifies redundant work.

## Sources

- `src/rendering/camera/culling.rs`: the original doodad, WMO and portal culling. Its 200/2,000/400 yd distances cite no source (commit `f475000f`), so they were not used.
- `src/rendering/model/animation/lod.rs`: the original NPC LOD thresholds.
- `~/Repos/solarityclient/crates/runtime/src/application/m2_spatial.rs`: build 12340 scenery size classes and radii.
- [core foot IK](../../../godot/core/src/foot_ik.rs), [Godot foot IK](../../../godot/rust/src/foot_ik.rs), and [stair regression fixture](../../../godot/tests/foot_ik_ground_drape.gd): root-offset behavior and Dazar'alor measurements.
- [solarityclient-performance-comparison](solarityclient-performance-comparison.md): earlier notes on scenery distance fade and cull by size class.
- `/home/osso/.worktrees/logs/windows120-fps-20261119/`: Linux frame segments, `perf` stacks, static receipts, tests and `windows-procedure.md`.

## See Also

- [[client-performance-techniques]]: source comparisons and unmeasured rendering candidates.
- [[solarityclient-performance-comparison]]: the reference client's culling pipeline.
- [[movement-performance]]: Bevy-side CPU measurements and the A/B method.
- [[stormwind-hilly-plaza]]: why the portal traversal ignores antiportals and requires a floor below the camera.
- [[release-fps-reprofile-2026-11-11]]: standard Stormwind and Ruby release profile costs.
