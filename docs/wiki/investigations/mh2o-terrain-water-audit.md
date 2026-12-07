# MH2O terrain water audit (G7)

Audit of the ADT `MH2O` loader and terrain water rendering against
[R-3d-terrain-water-mh2o](../../../../.local/state/wow-ui-sim/handoff/native-evidence-70688/R-3d-terrain-water-mh2o.md)
(Retail 12.1.5.70688). Every fact is matched or a gap, with the code that proves it.

## Fact table

| Decomp fact | Status | Evidence |
|---|---|---|
| The type id is the layer's first `u16`, verbatim, with no 1..20 rewrite and no type-8 retry on the terrain draw. | Matched after 2026-12-06 fix | `wow-adt/src/adt_tex_water.rs:12` reads the first field. `LiquidCatalog::surface` now uses the authored type for `LiquidFamily::Terrain` even when a LiquidObject row names a different type. `resolve_type_row` returns `Err` for a terrain miss; the 1..20 rewrite lives only in `wmo_liquid::group_liquid_type`. |
| Skip the layer when the material column is 10. | Matched | `liquid_data.rs:265-267` (`terrain_draws_surface`), called at `godot/rust/src/terrain/water.rs:111`. |
| Per-vertex heights sit on a 9x9 grid per chunk, plus 1 depth byte per vertex in units of 1/9 yd (as in MLLD). | Matched | `wow-adt/src/adt_tex_water.rs:181-215` reads the height floats then the depth bytes; `wow-adt/src/adt_water_geometry.rs:22` (`WATER_STEP = CHUNK_SIZE / 8.0`); `adt_water_geometry.rs:60-70` (`depth / 255`); `godot/core/tests/adt_water_geometry.rs:165` proves the 1/9 yd unit against the ADT terrain on 847 samples. |
| Coverage is 1 bit per tile. | Matched | `wow-adt/src/adt_tex_water.rs:110-145` (`read_exists_bitmask`, bit `y * width + x`); `adt_water_geometry.rs:24-26` (`quad_exists`). |
| Ocean is type 2 at height 0, plus a separate MapWater object (definition key 42). | MH2O heights matched; MapWater open | Type 2 at world y = 0: `godot/rust/src/terrain/water.rs:118-124`. `6cf912f36` keys the LVF 2 rule on MH2O type 2 with a sentinel format field. The engine has no separate WDT/WDL MapWater path; see the evidence below. |
| The Northshire water shader's depth scaling uses the 1/9 yd unit. | Matched | G13: `byte / 255 = depthYards / 28.333`; `liquid_depth_curve` and `build_mesh` curve this value once on the CPU. Type 5 saturates at byte 42 (4.67 yd); `water.gdshader` consumes `UV2.y`. The scene-view shore depth uses `Float_11`, not the authored depth byte. |

## Type-id correction — 2026-12-06

VERIFIED on cached ADT `1097023.adt` (HellfireRaid62 32_37), chunk 12 layer 0: the first two u16 values are 876 and 4013. `LiquidObject.csv` row 4013 names type 869, flow (direction 0, speed 1). Both types are material 13 / Fel, but `LiquidType.csv` type 876 has `Float_11=5` yd and type 869 has `Float_11=0.5` yd. The old resolver replaced the authored type with 869. The new terrain branch keeps 876 and preserves flow. WMO resolution remains unchanged. Real-ADT regression: `hellfire_terrain_uses_authored_type_despite_conflicting_liquid_object`.

VERIFIED: G7's missing-type draw branch does not skip, while the engine reports the miss and omits the layer. Both this behavior and the separate ocean MapWater object remain open, outside this correction.

**Proof:** Native extension rebuilt on local master `f4366de1b` and corrected code `138e2ce8b`, with fixture update `ea511c5f4`. Core suites passed: `liquid_water` 23/23, `adt_water_geometry` 5/5, `forever_liquids` 7/7, `wmo_liquid` 5/5.

**Forever A/B (2026-12-06):** `/syncthing/AgentShared/2026-12-06/mh2o/`, 1280x720 PNG captures using the offline production terrain preview and frozen liquid clock. HellfireRaid62 looks at engine point `(-2697.916, 316.987274, 431.25)` from `(-2722.916, 381.9873, 456.25)`. Both runs load FDID 1097023, with identical `Liquid876_4013_Block3` bounds. The actual shader's `floats_8.w` changes from 0.5 to 5, and `fel_params_0.y` from 2 to 0.2. VERIFIED by inspection: the dark Fel becomes vivid green with a wider luminous shore band, while rock silhouettes and terrain placement remain aligned. 200,603 of 921,600 pixels differ by more than eight RGB levels (any channel). The Northshire control at `(-8558,143.98892,500)` changes only 181 of 921,600 pixels by that threshold (0.020%); the water appears unchanged. This proves the correction changes visible material inputs, not exact Retail pixel parity.

## Unknown type and MapWater evidence — 2026-12-07

Addresses below are from Retail 12.1.5.70688, `Wow70688.decrypted.exe`, SHA-256 `24e5d36d3059574fbde5606f7d061bbab7e61082e310b10861aa955d17a9c18e`.

| Case | Verified behavior | Still open |
|---|---|---|
| Missing MH2O `LiquidType` | **VERIFIED:** `0x141c4450c` and `0x141c4502f` pass the record to `0x1439d5260` on a row miss, without retrying type 8. The descriptor clips geometry, not shading (`engine/g7/mh2o_draw.cpp:76-104,115-133`). | **UNVERIFIED:** The missing-row mesh's program, resources, and pass state. G11 Q1 shows the geometry item does not carry a material or a type; H1 Q2–Q4 shows that `0x141c28530` binds the mesh's byte at `+0x1c0`, not a per-record liquid material. The evidence does not establish the byte written for this case or the runtime pass bytes. The separate constant-key-5 submit does not establish that key for a missing MH2O row. |
| MapWater coverage | **VERIFIED:** `0x141c2b38f..0x141c2b3c6` passes WDT `MAIN` to `0x141c2b7b0`. The latter reads entry bit 1 under the `+0x10c` bit-0 gate and ORs those rows into `+0x20` (`0x141c2b867..0x141c2b895`, `0x141c2bce5..0x141c2bdbc`). The other input resolves WDL `MAOF`, advances past the height chunk, and marks the ADT coordinate only if a `MAOE` before `MAHO` contains sixteen `0xffff` words (`0x141c2b5c8`, `0x141c2b619`, `0x141bf37c0..0x141bf3841`). `0x141bf38a4` passes that bitmap into the `+0x228` merge. `0x141c47900` uses the union of those two 64-row bitmaps for a 65×65 corner-index grid. | **UNVERIFIED:** The full map-mode admission and final render behavior. The WDL scan requires `+0x10c` bit 0, `+0x10d` bit 1, and a nonzero `+0x4a8` (`0x141bf370b..0x141bf372f`); a bitmap receipt alone does not prove the scan runs. |
| MapWater definition | **VERIFIED:** `0x141c476d2..0x141c476fe` passes `(42, 2, factory)` to `0x14385d8e0`. `0x143869330` looks up key 42 in `LiquidObject`, not `LiquidType` (`engine/e1/liquid_definition.cpp:102-130`). A missing object for type 2/material 1 selects the shared definition at `0x146e6da80`. The environment also copies four static parameter blocks and assigns three texture references (`engine/g7/map_water.cpp:164-221`). | **UNVERIFIED:** The bound textures, program and draw state for this environment in an active render pass. No `MapWater` export name was found in the checked game DB2 exports or the local community listfile; that does not prove an exhaustive schema absence. |

**VERIFIED — asset control.** Cached Azeroth WDL FDID `775970` has an all-`ff` 32-byte `MAOE` at file offset `0x14fc84` (chunk header) for ADT `30_60`; its ADT FDID `777687` has 256 type-2 MH2O layers. ADT `31_58` instead has a partial `MAOE` at `0x14b2e4` in the same WDL, but its ADT FDID `777877` still has 35 type-2 MH2O layers. WDT `775971` has a `MAIN` first dword of `1` for both tiles (`0x792c`, `0x7534`) and `2` for entry `(0,0)` (`0x3c`). The two inputs are not substitutes for MH2O. The Retail `12.1.5.70448` and routed Forever `LiquidType.csv` each contain ID 2 (`Ocean`, `MaterialID=1`) and ID 8 (`Slow Slime`, `MaterialID=2`); their `LiquidMaterial.csv` files each have ID 1 (`LVF=0`), and neither `LiquidObject.csv` has ID 42. These exports corroborate the join; they are not asserted to be the 70688 tables.

**VERIFIED — fixture bound.** A bounded read of 1,536 cached numeric root ADTs found 207 with MH2O and 40,310 layers; every type in that sample was in at least one of the two checked exports. This does not rule out an unknown type in a particular product or outside the sample. **INFERRED:** substituting a water material for a missing row or merging type-2 MH2O masks into MapWater would not be a source-backed fix. Both runtime gaps stay open; no runtime code or capture changed.

## Ocean vertex-format gap fixed — 2026-11-08

`6cf912f36` — the ocean vertex-format rule was keyed on `liquid_object == 42`
instead of the layer's own type with a sentinel format field. A type 2 layer on a
real `LiquidObject` above 42 would have read its material's LVF 0 heights from a
depth-only block. The rule is now `liquid_object >= 42 && liquid_type == 2`, as the
decomp states ("the client returns 2 for type 2 whenever the format field is a
sentinel"). The same commit updates the two stale magma/fel tests that passed a
sub-42 value as the format field.

## Proof

- `godot/core/tests/liquid_water.rs` 21/21, `adt_water_geometry.rs` 5/5.
- New `ocean_coast_tile_places_type_two_layers_at_sea_level` on the real
  `azeroth_31_58` tile (FDID 777877): 35 type 2 object 42 layers with sentinel
  format 42, surface and minimum height 0.0, LVF 2 depths and emitted world y = 0;
  20 type 5/1 water layers keep their material LVF 0 and authored heights.
- Northshire `azeroth_32_48` (FDID 778027) keeps its 42 type 5 object 427 layers
  with authored depths (`northshire_stream_layers_carry_varying_vertex_depth`).

## Captures

Forever, 960 px JPEG, same pose before (master `fb61fee77`) and after
(`6cf912f36`): `/syncthing/AgentShared/2026-11-08/mh2o-water/`
(`northshire-{before,after}.jpg`, `ocean-{before,after}.jpg`). The fix changes no
shipped layer, so the pairs are identical within the water-animation repeat floor
(Northshire PSNR 74.6 dB, ocean 45.3 dB).

## Per-frame cost

`frame_benchmark.gd` at the Northshire water pose (1920x1080, 10 s segments,
private server UDP 5960). The fix is a no-op for shipped data, so the per-frame
cost is unchanged within host-load noise:

| Build | idle client ms | idle main-thread ms | idle render ms | draws | load 1 min |
|---|---:|---:|---:|---:|---:|
| master `fb61fee77` | 3.571 | 4.309 | 2.713 | 1737 | 41.59 |
| `6cf912f36` | 1.693 | 2.147 | 0.780 | 1735 | 37.41 |

The after run is faster at a lower host load; no regression.

## Sources

- [R-3d-terrain-water-mh2o.md](../../../../.local/state/wow-ui-sim/handoff/native-evidence-70688/R-3d-terrain-water-mh2o.md) — G7 MH2O record and descriptor passes; §4 does not trace the bitmap producers.
- Local 70688 decomp workspace `wow-retail-decompile/work/`: `engine-3d/e2-asm/maprange.txt` (exact MapWater input and gate instructions above), `decomp/12.1.5/src/engine/{g7,e1,h1}/` (descriptor, environment, definition and submit), and H1 `R-3d-liquid-submit-and-state.md` Q2–Q4 in the native evidence handoff.
- [R-3d-terrain-depth-curve-stage-and-data.md](../../../../.local/state/wow-ui-sim/handoff/native-evidence-70688/R-3d-terrain-depth-curve-stage-and-data.md) — the depth curve and flat-layer placement.
- [northshire-pale-water](northshire-pale-water.md) — the earlier MH2O depth and coverage work.

## See Also

- [liquid-rendering](../../specs/liquid-rendering.md) — the liquid rendering contract.
- [terrain](../systems/terrain.md) — the terrain system.
