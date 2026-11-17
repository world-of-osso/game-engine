# Release FPS reprofile — 2026-11-11

VERIFIED: The 2026-11-11 pinned-release profile measures a standard Stormwind idle pose and a Ruby Life Pools out-of-combat pose at 1920×1080 and ranks main-thread system medians; it does not provide a named render-function ranking or a controlled same-pose FPS A/B.

VERIFIED: The separate installed Windows PROD remeasurement from 2026-11-13 records two Stormwind views above 120 FPS; its single-build samples do not establish a code A/B.

## Installed Windows PROD sample — 2026-11-13

VERIFIED: Installed engine build `b1a8cb0ea` ran at 1920×1080 on an NVIDIA GeForce RTX 4070 Ti with VSync off; one 60-second focused `Performance` IPC sample and one approximately 60-second per-frame timing segment were collected at each pose.

| View | Performance FPS p50 | 1 Hz sample p1* | Performance frame-time p50/p99 | Per-frame p50/p95/p99 | Per-frame 1% low** |
|---|---:|---:|---:|---:|---:|
| Stormwind indoor | 338 | 299 | 3.022/3.521 ms | 2.939/3.360/3.711 ms | 269.5 FPS |
| Trade District outdoor | 336 | 302 | 3.120/3.912 ms | 2.917/3.427/3.825 ms | 261.4 FPS |

*VERIFIED: The 1 Hz p1 is the minimum of 60 one-second FPS readings, not a per-frame 1% low; the per-frame 1% low is `1000 / p99_frame_time_ms` from 20,219 indoor and 20,270 outdoor frames.

VERIFIED: Both medians and both per-frame 1% lows exceed the 120 FPS target; no A/B or code change was needed for this measurement.

VERIFIED: The reported main/render thread CPU times were 2.657/2.484 ms indoors and 2.779/2.615 ms outdoors, with 0.189–0.495 ms reported thread waits; last-frame render CPU/GPU monitors were 2.132/1.745 ms indoors and 1.665/2.028 ms outdoors.

INFERRED: These timings point to a CPU-side limit rather than a clear GPU limit, but the GPU monitor is a last-frame value and no GPU-utilization trace was collected.

VERIFIED, HISTORIC RECEIPT: The user-approved Windows receipt for build `d2a27ea97` reports 112.9 FPS median p50 and 91.8 FPS median 1% low across nine 300-frame segments on the same GPU, resolution, and VSync setting.

INFERRED: The current values are higher, but build, sample duration, and sampling method differ, and the historic receipt lists host load as unknown; this is not a controlled A/B or evidence for attributing the delta to a specific change.

VERIFIED, CLEANUP: The client and measurement tasks were closed/removed, all seven saved auth/layout file hashes match their baseline, and the installed runtime, extension, and manifest hashes match the readiness-stage values.

VERIFIED, HARNESS LIMIT: Both `run-status.json` files record `exit_code: null` despite an end timestamp; the fixture completion markers, 60 IPC readings per pose, Ready task state, and empty Godot process list establish collection completion, but not a numeric process exit code.

VERIFIED: The detailed results and raw evidence are under `data/diagnostics/fps-windows-prod-2026-11-12/analysis.md` and its `runs/indoor60-r2/` and `runs/outdoor60-r2/` directories.

## Poses and frame results

VERIFIED: In Stormwind, `Wrffps` stood at WoW `(-8855, 645, 97)`, yaw `3.141593`, at noon. The `idle_systems` segment recorded 5,064 frames, p50/p95/p99 frame times of 4.336/7.836/9.445 ms, and thread-sampler CPU of 3.766 ms/frame on the main thread and 3.727 ms/frame on the render thread.

VERIFIED: In Ruby Life Pools (map 2521), `Rubyfps` stood at client `(1450.0, 330.0121, 295.0)` out of combat. The 2,706-frame segment recorded p50/p95/p99 frame times of 12.437/19.715/23.299 ms, main/render thread-sampler CPU of 8.359/11.225 ms/frame, and 38 mean units.

VERIFIED: The separate Godot render CPU/GPU monitors read 3.014/3.105 ms in Stormwind and 8.555/4.987 ms in Ruby. These monitor values differ from the thread sampler and must not be treated as the same measurement.

UNVERIFIED: Do not attribute the gap between the two pose medians only to scene complexity. Their recorded 1/5/15-minute host loads were 24.21/21.07/24.88 in Stormwind and 28.35/46.43/48.05 in Ruby.

## Main-thread system medians

VERIFIED: The following are the five largest recorded per-system medians for each pose, in ms/frame. These values are not additive and do not rank render-thread functions.

| Rank | Stormwind | ms | Ruby out of combat | ms |
|---|---|---:|---|---:|
| 1 | Culling | 0.397 | Culling | 2.100 |
| 2 | Spell visuals | 0.174 | Spells | 0.206 |
| 3 | Ground detail | 0.131 | Targeting | 0.186 |
| 4 | Spells | 0.129 | Spell visuals | 0.183 |
| 5 | Player input | 0.090 | Player input | 0.161 |

UNVERIFIED: A named top-five render-function ranking is not supported. The Ruby `perf` report lost 10.46% of samples and shows raw Godot offsets instead of usable symbols, so it cannot establish a trustworthy function order.

## Packed surface-stream change and output parity

VERIFIED: Commit `39a6f13e72936b0e5526a2eb5f48666b8990ed84` retains the packed position and index streams used to build M2/WMO `ArrayMesh` surfaces. `RenderSurfaceCache` uses those streams instead of reading the surface arrays back from Godot.

VERIFIED: The baseline and after field-dump directories each contain 25 batch outputs, and all 25 files match byte-for-byte. A sorted filename-and-content aggregate SHA-256 is `d3fae098996ab36a023742596817734433a317ced0b8df8450ce04ed930fa187` for both sets.

VERIFIED, single-run observations: The extended uncapped field fixture recorded first-use times of 62/89/62/57/26 ms before and 53/70/50/47/20 ms after for flat/rug/stairs/wall/training. These are separate fixture runs, not a controlled FPS A/B. The 120-frame fixture passed on both versions. The default 30-frame limit was inconsistent: a baseline control passed, but other baseline and after attempts exceeded it.

## Same-pose FPS A/B status

VERIFIED: A fixed-pose Stormwind pair used the same `Wrffps` spawn to within 0.0001 yd and the same scene counts. Its measured values were:

| Build | p50 frame time | Main-thread CPU | Render-thread CPU | 1/5/15-minute host load |
|---|---:|---:|---:|---|
| Before | 7.533 ms | 6.205 ms | 6.828 ms | 21.18/25.69/24.28 |
| After | 8.759 ms | 7.267 ms | 7.815 ms | 36.58/30.56/26.20 |

UNVERIFIED: This pair does not establish a code effect because host load changed sharply. No Ruby before/after FPS pair was run. A quiet-host, same-pose A/B remains open; do not use the exploratory p50 delta as a performance claim.

## Build checks

VERIFIED: The debug and release extension builds exited successfully, `cargo fmt --all --check` exited 0, and the saved debug build output contains no Rust warning lines. The after release library SHA-256 is `f2364893f5d6dc5fd5b579dd9f068ffcaf9fc16d00421529cbd9493b123df8db`.

## Survival mode versus standard — 2026-11-16

VERIFIED, LIVE: The current-worktree matrix contains 24 accepted 20-second idle segments: three Standard and three Survival samples for Sentinel Hill and the vineyard in clear and rain. The pinned release Godot template ran at 1920×1080, camera yaw 0, pitch −0.35 rad, distance 15 yd and noon. The private server used `time=12:00 weather=clear|rain`. Standard used `ModeBaseline`; Survival used `RoofCanopy`. All 24 logs reached `FIXTURE FRAME_BENCHMARK_DONE`; every recorded spawn was within 0.5 yd of its requested position. Each Survival sample passed the health gate at setup and after measurement. The previous Goldshire runs were calibration, not part of this matrix.

VERIFIED: `p50` values below are the three 20-second segment medians and their median. The FPS equivalent is `1000 / median p50`; it is not mean FPS. CPU, render CPU, GPU and draw-call columns show the median of the three runs. The load column is the host's one-minute load average from scene setup.

| Pose | Weather | Mode | p50 ms, rep1/2/3 (median; FPS equivalent) | p95 median ms | Main CPU median ms | Render CPU median ms | GPU median ms | Draw calls median | 1-min load range |
|---|---|---|---|---:|---:|---:|---:|---:|---:|
| Sentinel Hill | Clear | Standard | 3.682 / 2.738 / 2.735 (2.738; ~365 FPS) | 3.299 | 1.842 | 2.016 | 2.195 | 998 | 13.60–24.23 |
| Sentinel Hill | Clear | Survival | 2.955 / 2.698 / 2.733 (2.733; ~366 FPS) | 3.030 | 1.428 | 1.118 | 2.155 | 888 | 10.87–23.62 |
| Sentinel Hill | Rain | Standard | 2.817 / 2.759 / 2.744 (2.759; ~363 FPS) | 3.342 | 1.837 | 1.927 | 2.183 | 991 | 7.18–9.51 |
| Sentinel Hill | Rain | Survival | 2.762 / 2.721 / 4.061 (2.762; ~362 FPS) | 3.104 | 1.468 | 1.426 | 2.167 | 890 | 7.83–9.86 |
| Vineyard | Clear | Standard | 4.627 / 7.151 / 4.606 (4.627; ~216 FPS) | 4.975 | 1.548 | 1.328 | 3.946 | 1181 | 14.25–25.28 |
| Vineyard | Clear | Survival | 5.536 / 7.445 / 4.842 (5.536; ~181 FPS) | 8.036 | 1.890 | 2.086 | 5.609 | 1228 | 11.35–17.72 |
| Vineyard | Rain | Standard | 4.645 / 4.692 / 4.810 (4.692; ~213 FPS) | 5.224 | 1.691 | 2.107 | 3.933 | 1181 | 5.27–13.38 |
| Vineyard | Rain | Survival | 4.698 / 4.704 / 5.978 (4.704; ~213 FPS) | 5.307 | 1.737 | 2.066 | 3.785 | 1229 | 6.96–21.20 |

VERIFIED: The paired differences below are Survival minus Standard for each replicate; their median is the decision statistic. One rain replicate at each pose exceeded +1 ms, but neither increase repeated. Vineyard clear was positive in all three replicates, but every pair was below +1 ms.

| Pose | Weather | p50 delta ms, rep1/2/3 (median) | Main CPU delta median ms | Render CPU delta median ms | GPU delta median ms | Draw-call delta median |
|---|---|---|---:|---:|---:|---:|
| Sentinel Hill | Clear | −0.727 / −0.040 / −0.002 (−0.040) | −0.550 | −0.898 | −0.042 | −109 |
| Sentinel Hill | Rain | −0.055 / −0.038 / +1.317 (−0.038) | −0.516 | −0.501 | −0.004 | −101 |
| Vineyard | Clear | +0.909 / +0.294 / +0.236 (+0.294) | +0.021 | +0.151 | +0.155 | +48 |
| Vineyard | Rain | +0.053 / +0.012 / +1.168 (+0.053) | +0.151 | +0.214 | −0.158 | +49 |

VERIFIED, SYSTEM PROFILE: Eight-second system samples on Survival replicate 3 show the largest common timers as Culling (0.146 / 0.230 / 0.170 / 0.409 ms), Ground detail (0.074 / 0.130 / 0.098 / 0.193 ms) and Spells (0.085 / 0.113 / 0.095 / 0.153 ms), in Sentinel-clear, Sentinel-rain, vineyard-clear, vineyard-rain order. Survival-specific timers stayed below 0.005 ms; the largest was Survival HUD at 0.0042 ms. The highest recorded common timer was Culling at 0.409 ms in vineyard rain. No profile shows a survival-only CPU cost near 1 ms.

INFERRED, per the lead's decision rule: Survival did not add a consistent cost of about 1 ms/frame at either pose in clear or rain. The current-worktree samples range from 2.698 to 7.445 ms p50, far above the 20 FPS lane captures. Attribute those captures to host contention, not the measured mode overhead. The two isolated rain increases coincide with noisy frame-time tails; they do not repeat in the other pairs. The unlanded WP7b fire/flood, WP14 wood, WP15 story and WP16 stations lanes were not edited or isolated here, so this matrix assigns no cost to those lane-only changes.

VERIFIED: No renderer or survival product code changed, so no before/after crop or `rebuild_guard_live.gd` run applies. The only code changes are reusable benchmark fixtures. The first exploratory Sentinel-clear sample was excluded after its helper checked the wrong sign for the converted ground axis; the official matched batch was rerun and passed the corrected position check.

## Sources
- [Survival mode benchmark selector](../../../godot/tests/survival_fps_benchmark.gd) — enters Survival before delegating to the same idle profiler.
- [Release frame profiler](../../../godot/tests/_fps_reprofile_frame_benchmark.gd) — fixed noon camera, 20-second idle segments and per-system samples.
- [Survival precipitation](../../../godot/rust/src/survival_environment/precipitation.rs) and [environment owner](../../../godot/rust/src/survival_environment/mod.rs) — measured survival weather paths.
- Private live JSON, logs and screenshots are in `target/survival-fps-live/` in the `survival-fps` worktree; this path is not tracked.

- `data/diagnostics/fps-reprofile-f4d96c3be-2026-11-11/stormwind-release.log` — Stormwind release segments and system medians.
- `data/diagnostics/fps-reprofile-f4d96c3be-2026-11-11/ruby-party-release.log` and `ruby-party-segments/ooc.json` — Ruby release segment and system medians.
- `data/diagnostics/fps-reprofile-f4d96c3be-2026-11-11/ruby-party-release.perf.data.report.txt` — limited `perf` report.
- `data/diagnostics/fps-reprofile-f4d96c3be-2026-11-11/drape-before-dump.log`, `drape-after-extended.log`, `drape-before-dump-extended/`, and `drape-after-dump-extended/` — field timings and output bytes.
- `data/diagnostics/fps-reprofile-f4d96c3be-2026-11-11/ab-stormwind-before-fixed-segments/` and `ab-stormwind-after-fixed-segments/` — fixed-pose exploratory pair.
- `data/diagnostics/fps-windows-prod-2026-11-12/analysis.md`, `runs/indoor60-r2/`, and `runs/outdoor60-r2/` — current installed Windows PROD samples, per-frame timings, and screenshots.
- `data/diagnostics/windows-release-flow-2026-11-05/FPS-RECEIPT-2026-11-06.md` — user-approved historical Windows FPS receipt.
- [Render-surface cache](../../../godot/rust/src/render_surface.rs), [M2 mesh builder](../../../godot/rust/src/assets/mod.rs), and [WMO mesh builder](../../../godot/rust/src/wmo/scene.rs).

## See Also

- [[crowd-combat-fps]] — Battle Shout draping and first-use surface costs.
- [[follower-combat-fps]] — Ruby Life Pools profiles.
- [[survival-environment]] — Survival weather and environment updates measured here.
- [[survival-bases]] — The vineyard scene and settlement objects used in this comparison.
- [[godot-stormwind-fps]] — Stormwind performance history.
