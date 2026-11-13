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

## Sources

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
- [[godot-stormwind-fps]] — Stormwind performance history.
