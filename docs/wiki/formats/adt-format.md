# ADT Format

ADT files are WoW's terrain tile format. Each map tile is a 533.3×533.3 unit square divided into a 16×16 grid of MCNK chunks. Modern WoW splits the tile into three companion files that must all be loaded together.

Parser ownership/features: [shared wow-formats crates](../systems/wow-formats.md). ADT/WDT metadata is in `wow-adt`; client terrain assembly remains in core.

## Split Files

| File | Suffix | Content |
|------|--------|---------|
| Root | `.adt` | MCNK heightmaps, vertex normals, hole masks |
| Texture | `_tex0.adt` | Texture layers (MCLY), alpha maps (MCAL), MDID/MHID FDID chunks |
| Object | `_obj0.adt` | MDDF doodad placements, MODF WMO placements |

Companion files share a base FDID; the engine derives `_tex0` and `_obj0` FDIDs from the root FDID via the community listfile (path-based sibling lookup).

## Far-terrain LOD liquid

**VERIFIED:** The retained `_lod.adt` payloads `4334712`, `4335067`, and `4335112` contain `MLLD`. The [liquid investigation](../investigations/northshire-pale-water.md#retail70688-clean-room-corrections--2026-11-05) records the 128×128 depth map, independent one-bit coverage, and depth-unit evidence. This is a per-tile companion, not `MH2O` from the root ADT, WMO `MLIQ`, or map-wide `WDL`.

**VERIFIED (2026-12-08):** The [root ADT stream](../../../godot/rust/src/terrain/streaming.rs) requests a 3×3 window; the [tile builder](../../../godot/rust/src/terrain/material.rs) draws its root MH2O. Outside loaded ADT tiles, the [WDL horizon](../../../godot/rust/src/terrain/horizon.rs) draws fog-colored height meshes from `MAOF`/`MARE`/`MAHO`. It does not read `_lod.adt` or draw liquid. The [liquid spec](../../specs/liquid-rendering.md#known-gaps-current-cycle) keeps MLLD rendering open until there is a native `_lod.adt` draw path.

## MCNK Chunks

Each MCNK is a 33×33 vertex heightmap (inner 9×9 grid + outer ring, interleaved). Key sub-chunks:

| Sub-chunk | Content |
|-----------|---------|
| `MCVT` | 145 height values (float), relative to chunk base Z |
| `MCNR` | 145 compressed normals (3 signed bytes each) |
| `MCLY` | Up to 4 texture layer definitions (FDID reference, flags, alpha map offset) |
| `MCAL` | Alpha maps for layers 1–3 (layer 0 is fully opaque base) |

MCAL storage follows the map's WDT MPHD flags. With 0x4 or 0x80 (big alpha), a layer is RLE if MCLY 0x200 is set and otherwise 4096 bytes; without them it is 2048 4-bit bytes. Each layer ends at the next alpha-mapped layer's offset. Retail Azeroth's MPHD is `0x3ca` (0x80 without 0x4). See [terrain-blend-steps](../investigations/terrain-blend-steps.md) for blend modes and MTXP height defaults.

MCNK header records the chunk's world-space origin. The 33×33 grid spans one chunk: 16 inner quads × 8 units = 128 units per side, plus a shared border row/column with neighbors.

## Coordinate System

ADT coordinates are WoW world-space (Y-up, right-handed). The engine maps them to Bevy `(X, Y, -Z)`. MCNK stores world X at header offset `0x68`, world Y at `0x6c`, and base height at `0x70`.

MCVT rows advance toward negative Bevy X; columns advance toward positive Bevy Z. The renderer, client heightmap, and [server terrain sampler](../../../game-server/docs/wiki/systems/networking.md#terrain-height-sampling) use this basis. The former row/column transpose reconstructed hills incorrectly while leaving authored doodad transforms unchanged.

## Heightmap Topology

The 145-value grid is a diamond-tessellated 9×9 outer / 8×8 inner layout. Each outer cell is four triangles meeting at its authored inner center vertex. Mesh winding points upward after coordinate conversion. Shared MCNK edges are authored data and are no longer averaged by a parser seam pass; averaging had combined wrong edge samples and altered terrain heights.

## Terrain Normals

MCNR raw bytes `[b0, b1, b2]` map to Bevy `[b0, b2, -b1]`. Commit `510b44a5` corrects the former `[b2, b1, -b0]` production decode. A height-derived permutation check over `2703_31_37.adt` aligns the supported mapping at mean dot `0.997198` versus `0.089730` before the correction. Parser regressions are GREEN; rendered terrain validation remains pending. See [character-select ground patch](../investigations/charselect-ground-patch-dark-terrain.md).

## MDDF / MODF Placements

`_obj0` files contain placement records for M2 doodads (MDDF) and WMO world map objects (MODF).

**Rotation mapping** (stored → Bevy): ADT stores `[X, Y, Z]` Euler angles. The engine converts to `[Z, Y-180, -X]` applied in `YZX` order. This was determined empirically against the Adventurer's Rest campsite and cross-referenced with Noggit3's `from_model_rotation` transform.

FDID chunks in `_obj0`:
- `MDID` — diffuse texture FDIDs for doodads
- `MHID` — height texture FDIDs

## Warband Scene Tile Loading

For character-select scenes, the primary tile must be loaded first; sorting the tile list by tile coordinates can accidentally promote a supplemental tile (e.g. a neighbor waterfall tile) ahead of the tile that contains the actual terrain feature. The engine uses a dedicated `ensure_warband_terrain()` call rather than taking the first element of the sorted full tile list.

## Sources

- [docs/adventurers-rest-mountain-brief.md](../adventurers-rest-mountain-brief.md) — tile selection bug and mountain visual revalidation context
- `world-of-osso/wow-formats/wow-adt/src/adt.rs` — raw parser; [client terrain adapter](../../../godot/core/src/adt.rs)
- `../../../game-server/crates/server/src/terrain_height.rs` — matching server sampler
- [docs/world-object-rotation-investigation-2026-03-22.md](../world-object-rotation-investigation-2026-03-22.md) — MDDF/MODF rotation mapping derivation
- [Shared format readers](../systems/wow-formats.md) — split-file parser ownership and client re-exports
- [wowdev wiki: ADT/v18, `_lod.adt` / MLLD](https://wowdev.wiki/ADT/v18#MLLD) — external format reference; page not reachable during this audit. The retained payloads and the linked liquid investigation are the evidence for the decoded layout.

## See Also

- [[casc-format]] — how ADT FDIDs are resolved from CASC archives
- [[wmo-format]] — WMO objects placed via MODF records
- [[m2-format]] — M2 doodads placed via MDDF records
- [[db2-format]] — DB2 tables for light/skybox lookup driven by world position
