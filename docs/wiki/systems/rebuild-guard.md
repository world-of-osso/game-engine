# Rebuild guard

Per-frame full-scene rebuilds slipped in more than once: the world light re-sampled and
rebuilt the sky cubemap every frame under the live clock (fixed in 5956248db, 186601b7e,
4f2a03275), nameplates reset their label theme every frame (7f7d77f62), and the profession
list rebuilt every frame (cac81b01c). The rebuild guard counts those operations so a new
one fails a test instead of costing frame time silently.

## Counters

`godot/rust/src/rebuild_guard.rs` keeps one atomic counter per category and the first call
site since the last `RebuildCounters.take()`: the `#[track_caller]` location, an optional
detail (frame or node path) and the nearest extension frames of a backtrace, symbolized
only by `take`.

| category | counted at |
|---|---|
| `sky_cubemap` | `lighting::create_cubemap`, `update_cubemap` |
| `environment` | each world light `WorldLighting::sync` applies |
| `material_rebind` | each material `TerrainLight::bind*`/`clear_model` writes (call site of the caller), and each changed Survival HUD material parameter |
| `shader_broadcast` | `set_global_shader_parameter` (every client global uniform write) |
| `mesh_build` | `new_array_mesh`, ribbon surface rebuilds (dynamic region uploads are not rebuilds) |
| `shader_material` | `new_shader_material`, particle material duplicates |
| `theme` | `ThemeOverrides::change_theme_*_override` (sets only a changed value), `new_style_box` |
| `ui_tree` | registry projection node creation/removal and part rebuilds, nameplate spawn/free, and battleground art discovery |
| `shadow_atlas` | root viewport/directional atlas settings changing between frames (`tests/rebuild_guard.gd`; no client code sets them) |

`take()` also returns `world_events` (unit visuals attached: the world changed) and
`objects_created`, Godot's gross object count from the ObjectDB validator counter.

## Reports

`godot/tests/rebuild_guard.gd` wraps a measured window: `rebuilds_per_frame`,
`rebuild_counts`, `rebuild_sites`, `world_events` and `godot_per_frame` (pipeline
compilations, texture/buffer/video memory, object/resource/node count deltas). Every
`frame_benchmark.gd` `BENCH_SEGMENT` carries them.

## Invariant

`godot/tests/rebuild_guard_live.gd` enters the world like the frame benchmark, keeps the
live clock, holds the receipt camera, settles 10 s and measures 10 s idle windows. A
window in which a unit visual entered the scene is reported and measured again (up to
three). The steady window fails when a category exceeds its `ALLOWLIST` budget:

- `shader_broadcast`: 1 per frame (`liquid_animation_time_ms`, uv_animation.rs) plus 32
  per lit-time step (bind_scene's light, fog and water globals);
- `environment`: 1 per lit-time step (0.9375 s at the realm's real-time speed);
- `sky_cubemap`: 1 per lit-time step (the reflection cube is rewritten only when a light
  application changes the dome's colour stops). `tests/rebuild_guard_budget.gd` checks
  these budgets with the receipts' counts.

Lit-time steps are counted on the client clock (`GameClient.world_minutes`, 1/32
half-minute per step): the boundaries crossed between the two takes plus one step already
due at the start (`rebuild_light_steps`). A wall-clock count failed the f4654f139 receipt's
outdoor idle_1: the harness screenshot before the segment stalled the step due about 0.5 s
earlier into the segment's first frame, so 1.64 s held three applications while the client
applied each step exactly once (Windows DIAGNOSTIC with the lit clock shifted to the
receipt's time of day, `data/diagnostics/fps-120-close-2026-11-06/windows-diag-light4/`).

Run it at both receipt poses (indoor -8785.9 820.7 97.65 yaw 0, outdoor -8855 645 97
yaw 180°) with `BENCH_SCRIPT=rebuild_guard_live.gd`-style launches of the frame benchmark
environment (`GODOT_TEST_SERVER`, `BENCH_ACCOUNT`, `BENCH_CHARACTER`, `BENCH_CAMERA_YAW`).

## Proof — 2026-11-07

Linux debug library, live clock, 10 s windows (logs in
`data/diagnostics/fps-120-close-2026-11-06/rebuild-guard/`):

| build | indoor | outdoor |
|---|---|---|
| 8d0bea36d + guard | PASS | **FAIL**: `sky_cubemap` 161 in 161 frames and `environment` 161 (budget 11) at `lighting::update_cubemap < WorldLighting::sync < GameClient::update_world_lighting`; 5313 global writes |
| 5cb2b9d17 + guard (9c11889b9) | PASS (0 rebuilds, 356 liquid-clock writes) | PASS (`environment` 10, `shader_broadcast` 850 within budget) |

The first master run also failed on `theme`: `ExperienceBarText` was re-themed twice per
text update (style_label's base font, then update_label's resolved font), about 1.2
sets/s; fixed in bdc023989. Windows that saw an NPC enter view counted the unit's
materials and meshes (`attach_unit_visual`) and were measured again.

## Survival needs during a sip — 2026-11-18

The HUD writes changed uniforms on server updates and span retirement. The liquid clock animates the arc between those updates without touching the UI tree or the ring material. See the [private Forever sip proof](../../specs/survival-needs-hud.md#private-forever-sip-proof--2026-11-18) for counters, pixels and the capture-time limit.

## Minimap clock-tick flake — 2026-11-09

About one guard run in three failed on `ui_tree 1` at `MinimapDisplay` (master too). Each
in-game minute changes the minimap clock text; that relayout marked `MinimapDisplay`
render-dirty with no change, and the projection redrew any render-dirty frame that draws a
dynamic texture, so it re-uploaded the unchanged composite. The projection now compares the
dynamic texture pixels each frame last drew (168aa14b8). With 65 s windows, each holding a
minute tick, master counted `ui_tree` 1 and the fix 0 in all three windows; 10 s windows
passed 5 of 5 (logs `data/diagnostics/fps-120-close-2026-11-06/profile/g{m,f}-long.log`, `gf-*.log`).
`ui_projection_parity.gd` steps 10-11 check that a dirty mark keeps a dynamic texture's
parts and new pixels redraw them.

## Battleground HUD art discovery

The native PvP host discovers screen texture FileDataIDs only when the `PvpView` or active skin changes. Discovery rebuilds a temporary registry and counts once as `ui_tree`; the steady frame has no allowance for this work. The targeted Forever test activates a Silvershard HUD, checks that a cart ownership update discovers its atlas, and checks that the next 120 identical updates do not run discovery.

## Rule

AGENTS.md: a per-frame path that touches materials, environment, meshes or UI theme/tree
is change-driven and counts here; allowlist entries cite their source.
