# M2 Format

M2 is Blizzard's model format for characters, creatures, doodads, and spell effects. Each model consists of a root `.m2` file (the MD21 chunk container), one or more `.skin` files for render batches, and optionally an external `.skel` file for HD models.

Parser ownership/features: [shared wow-formats crates](../systems/wow-formats.md). Client Model assembly and simulation remain in core; authored-data fixtures remain in game-engine.

## File Structure

The root `.m2` file is a chunked binary. The primary chunk is `MD21` (magic `MD20` at offset 0), which contains the main header. Subsequent top-level chunks are identified by 4-byte tags:

| Chunk | Purpose |
|-------|---------|
| `MD21` | Main header: vertices, bones, sequences, materials, texture units, attachments, lights, particles |
| `TXID` | Texture FDIDs (supersedes legacy path strings in MD21) |
| `SFID` | Skin file FDIDs |
| `SKID` | Points to external `.skel` file FDID (HD models only) |

For HD models (e.g. `humanmale_hd.m2`), the `.skel` file is a separate chunked binary:

| Chunk | Purpose |
|-------|---------|
| `SKB1` | Bones (216 for human male HD) + per-bone animation tracks |
| `SKS1` | Animation sequences (422 for human male HD) + global sequences |

Legacy models embed bones and sequences directly in `MD21`.

## Ribbon emitter scalars (2026-10-13)

Retail `M2Ribbon` uses176-byte records and a32-bit bone index. Two texture/material reference arrays are followed by four20-byte tracks (colour, fixed16 alpha, height above, height below). Edge density/lifetime/emission-angle scalars follow at0x74/0x78/0x7c, with tile rows/columns at0x80/0x82; they are not at0x94/0x98, which overlap later tracks. Local WebWowViewerCpp `M2FileHeader.h::M2Ribbon` and `CRibbonEmitter` establish layout/meaning. Authenticated69933 model1417024 (`ribbontrail_rainbow.m2`, Prismatic Bauble) has one ribbon: bone1,50 edges/s,0.5-second lifetime, angle0,1×1 tiles. Wrong offsets returned near-zero density and NaN lifetime. Real-asset regression `core/tests/m2_ribbons.rs` reproduces that failure. Source metadata now retains reference arrays and animation tracks. Native kit models use world-space historical edges, source50Hz sampling,0.5s expiry, source animation defaults and material flags. CRibbonEmitter initialization rounds fractional edge density upward and clamps lifetime to at least0.25s. Its first update warms one edge interval plus0.0001s; subsequent updates clamp delta to lifetime before interpolating the complete owner movement segment. Every retained edge uses the current animated texture tile, not its birth tile. Concrete regressions cover2.5 edges/s,0.1s authored lifetime, a2s movement frame and a0→1 tile transition. Actual movement raster RED0 pixels becomes Modern2880/four bands and Forever2994/five bands; no metadata-only rendering claim. Ribbon UV transforms follow the model flag0x20000 and emitter lookup base plus material pass, as CRibbonEmitter's fragment bindings do. Native materials sample the existing source texture-matrix tracks on model/global time and apply the affine matrix before texture sampling. Real1865728 bytes reproduce the former transform1 refusal and encode global-sequence1 translation from(0,0,0) to(0,-1,0) over1267ms. Nonmatching texture/material reference counts remain explicitly unsupported; source1417024 has no enabled animated transform. See [ribbon contract](../../specs/m2-ribbons.md). [Toy contract](../../specs/toy-box.md).

The pinned `wow-m2` parser reads the priority plane as little-endian `i16` at ribbon-record offset `0xac`. Dark Harvest model `5501324` has four planes of `125` and four of `135`. The generated local ribbon census covers 5,466 records and 58 distinct planes. A native material uses the closest slot in Godot's −128..127 interval that leaves one slot for each lower and higher census rank. Both slot limits increase with rank, so known planes cannot tie or reverse. Rerun `python3 scripts/census_ribbon_priorities.py` when new data introduces a plane. The [ribbon contract](../../specs/m2-ribbons.md#known-gaps-current-cycle) records the separate particle ordering boundary.

## Bones and Skeleton

- Bone indices in M2 vertices are **global** skeleton indices — not local per-geoset indices.
- The skin file's bone lookup table remaps local vertex bone indices to global indices; this remap must be applied or vertices bind to wrong bones.
- HD models carry bones in `SKB1`; legacy models carry them inline in `MD21`.
- Key bone IDs: jaw = 7 (bone index 88 on human male HD, parent = head at 39).

### Face bone-set companions

A chunked M2 or its external SKEL defines the array of allowed `.bone` FDIDs in `BFID` (little-endian `u32`). A `.bone` starts with version `1` (`u32`), then `BIDA` (`u16` indices into the active rig) and `BOMT` (one little-endian 4×4 affine matrix per index). An absent index leaves the sampled local transform unchanged. Read each file relative to the authored product, not by listfile suffix or animation ID.

**VERIFIED, Retail 12.1.5.70688:** In `Wow70688.decrypted.exe`, `0x141995260` scans the rig's FDID array and sets the override index to `-1` for a miss; `0x1419ad350` and `0x1419dc270` read the chunks and map each authored joint to its BOMT row. `0x14199a3b9` tests the selected index, looks up that row, and calls `0x14022bc80` to multiply it before restoring the pivot and sampled translation and concatenating the parent. The external skeleton path performs the same row lookup at `0x1419e240c` and inlines the multiply. In column-vector notation, the animated local affine has linear part `BOMT.linear * sampled.linear`; the origin is `local_pivot + sampled.translation + BOMT.translation`. The runtime conjugates the basis into `(x,z,-y)` and retains the exact basis, including shear when a nonuniformly scaled offset composes with an animated rotation.

Sources: inspected Retail bytes, 70448 `.m2`/`.skel`/`.bone` receipts and `godot/core/src/asset/m2_bone_set.rs`. [wowdev BONE](https://wowdev.wiki/BONE) returned HTTP 403. The cached wow.export `BONELoader.js` and [wowlib BoneFile](https://skarndev.github.io/wowlib/python/m2/entities/#bonefile-the-bone-facial-poses) corroborate the chunk roles, not the composition order. See [Face customization](../systems/character-creation.md#retail-face-bone-sets-2026-11-19) for the DB2 join.

## Animation Sequences

Each sequence has a `blend_time` used for crossfade transitions (minimum 150ms enforced). Tracks are stored per-bone per-sequence as M2Track arrays (translation, rotation, scale). A sequence without flag `0x20` (`M2_SEQUENCE_IN_FILE`) and not an alias (`0x40`) keeps its keyframes in the `.anim` file its (animation ID, variation) `AFID` entry names (in the `.skel` for HD models, in the `.m2` otherwise): the track's inner M2Array headers stay in the skeleton/model, their element offsets are relative to the `.anim`'s `AFSB` chunk data (skeleton bones) or `AFM2` (model tracks). HumanMale HD 1011653: SitGround 97 → 1012989, Sleep 100 → 1012994; Stand, Ready1H 26, ReadyRifle 48 and KneelLoop 115 are in-file. `file_loader::load_anim_file` extracts them beside the model as `{fdid}.anim`; a missing file or a track past its chunk leaves that sequence's track without keyframes. HumanFemale HD 1000764.skel re-extracted on 2026-09-30 puts all 197 populated tracks of 1000800.anim (animation 74) inside its AFSB chunk; the earlier copy fit only 35, and bone 128's 91 rotation keys end 8 bytes before the chunk's end. See [[npc-stance-gear]].

Sequence records retain signed `frequency` at0x10, replay bounds at0x14/0x18, and `variation_next` at0x3c. The link enumerates weighted alternatives of the same animation ID, not the animation to play next in time. The alias field at0x3e is separate and was not reinterpreted. See [weighted loop playback](../systems/animation.md#weighted-loop-variations) for implemented coverage and the remaining nonzero-replay limitation. Primary format reference: [wowlib M2 records](https://skarndev.github.io/wowlib/python/m2/records/).

## Geosets and Skin Files

Geosets are sub-meshes selected at runtime based on `mesh_part_id` (mpid = `group * 100 + variant`). Variant 0 = hidden, 1+ = visible options. See [[geosets]] for the full group table.

Skin files contain render batches that pair a submesh with a material and a texture unit. The `indexStart` field is u16 but HD models overflow it (>65535 triangle indices); the engine computes `triangle_start` as a cumulative sum instead of reading the overflowing field directly.

## Materials and Render Flags

The `M2Material` table (parsed from MD20 offset `0x70`) holds per-batch `flags` and `blend_mode`
(WebWowViewerCpp `1a8cccb` `m2Object.cpp` createM2Material, `M2MeshBufferUpdater.cpp`):

| Flag | Meaning |
|------|---------|
| `0x01` | Unlit (IsAffectedByLight off) |
| `0x02` | Unfogged |
| `0x04` | Two-sided (no backface cull) |
| `0x08` | No depth test |
| `0x10` | No depth write (blended batches otherwise still write depth) |

Blend mode -> `EGxBlend` (M2BlendingModeToEGxBlendEnum) and GL factors: 0 Opaque, 1 AlphaKey
(discard combiner alpha < 128/255), 2 Alpha (SRC_ALPHA, 1-SRC_ALPHA), 3 NoAlphaAdd (ONE, ONE),
4 Add (SRC_ALPHA, ONE), 5 Mod (DST_COLOR, ZERO), 6 Mod2x (DST_COLOR, SRC_COLOR), 7 BlendAdd
(ONE, 1-SRC_ALPHA). The written colour and alpha clamp to [0, 1] (UNORM attachment).

BlendAdd (7) glides on premultiplied output: with (ONE, 1-SRC_ALPHA) an unpremultiplied texel
of alpha 0 still adds its full colour, so a soft sprite paints its whole quad and overlapping
quads saturate into a flat sheet with straight edges. Both shaders write colour times alpha for
this mode: `m2.gdshader` for meshes (4cd7bc671) and `particle_composite.glsl.in` for M2 particles
(30937455f). Add (M2 blend 4 -> GX 3, SRC_ALPHA/ONE) and NoAlphaAdd (M2 blend 3 -> GX 10,
ONE/ONE) keep unpremultiplied colour, as their factors expect.

**BlendAdd known gap (2026-11-06, narrowed 2026-11-07).** `m2.gdshader` premultiplies BlendAdd
output; WebWowViewerCpp (`commonM2Material.slang:269`) writes it straight. Retail maps M2 blend 7
to GxBlend 13 = ONE / INV_SRC_ALPHA (12.1.5 and Forever binaries), which expects a premultiplied
source. Retail 12.x captures of Death and Decay now exist and read as a translucent darkening
(`retail-ref/user-12x/`), which the premultiplied path produces once the third slot masks the
batch; premultiplied and straight differ only in how the additive layer saturates. Before the
third slot masked the batch, the offline preview (`foot_ik_ground_drape.gd` `drape_trigger`, ground
batches pixel shaders 7 Mod_Mod2x and 8 Mod_Add) drew a 17.7 yd bright-red noise square in every
variant tried: premultiplied, a soft-edged fiery layer (about 158k px changed at 3-9 s); straight,
a pinker hard-edged quad (159k px); premultiplied with PS8's additive specular zeroed, a dark
layer. An earlier premultiplied capture changed only 15-99 px at
3-9 s; a rerun of the same build drew the layer, so that run's replay drew nothing and it is
not evidence. `m2_blend_pixels.gd` reports its blend 7 case (WebWowViewerCpp's straight
expectation) as a known gap instead of asserting it. Captures:
`/syncthing/AgentShared/2026-11-06/fps-120-close/blend7-decay-6-premul2-nospec-straight.jpg`.

NoAlphaAdd is unexercised: of 80,782 extracted M2s, material blend modes are 0:86,346,
1:23,814, 2:67,951, 4:34,791, 5:325, 6:2,170, 7:8,036 and none use blend 3, so the shader's
GX 10 path (which writes texture alpha rather than 1) has no scene to verify against.

## Batch Shaders

A skin batch's `shader_id` and `textureCount` select a pixel shader (combiner, `calcM2FragMaterial`,
37 ids) and a vertex shader (texture-coordinate generator, `calcM2VertexMat`, 19 ids), retail
"Legion logic" (`getPixelShaderId`, `getVertexShaderId`):

- `shader_id & 0x8000`: row `shader_id & 0x7FFF` of the 36-row `M2ShaderTable`. `0x8000` itself is
  row 0, Opaque_Mod2xNA_Alpha + Diffuse_T1_Env: the env shine of armor and characters (1,335 of
  17.8k local batches). WotLK's `getShaderNames` numbering (0x8001 = Mod2xNA_Alpha) is not retail.
- Otherwise, one texture: pixel 0 (Opaque) or 1 (Mod, `shader_id & 0x70`); vertex Diffuse_T1,
  Diffuse_T2 (`0x4000`) or Diffuse_Env (`0x80`). Two or more: `shader_id & 7` picks the Opaque_*
  or Mod_* combiner, `0x80`/`0x8`/`0x4000` the vertex shader.
- Up to four textures are sampled: `textureLookup[textureComboIndex + j]`.
- Env coordinates are the view-space sphere map `posToTexCoord`; edge fade (vertex shaders 9, 12,
  13) scales the mesh colour and alpha by `clamp(2.7 (N.V)^2 - 0.4)`.
- Combiner specular (Add/AddAlpha terms) is added after lighting, times the mesh colour.
- A **three-texture Mod_Add** batch (pixel 8, `shader_id 0x4013` on the ground effects) masks its
  whole stage with the third slot: coverage is `(t0.a + t1.a) * t2.a` and the additive layer is
  `t1.rgb * t2.a`. The third slot has no texture transform of its own (`textureTransformsLookup`
  entry -1 on 1522961) and is sampled at the mesh's first coordinate, once across the quad. Its
  alpha is what makes the footprint round: those masks are 0 at the texture corners, 0.1-0.3 over
  the inside and 0.5-0.9 in a rim band, and the ground quads are diamonds whose UV corners sit on
  their tips, so the transparent corners fall outside the disc. Verified against the retail 12.x
  screenshots in `/syncthing/AgentShared/2026-11-07/dnd-sharpness/retail-ref/user-12x/`:
  round edge, see-through interior, darkening strongest near the rim, red only where the red
  layer's own mask is opaque.

Mesh colour is `colors[colorIndex]` (RGB, alpha); mesh opacity is its alpha times texture weight 0
(`transparencyLookup[textureWeightComboIndex]`) unless batch flag `0x40` is set. Weights 0..2 also
feed the `_Wgt`/crossfade combiners. A batch whose opacity is below 0.0001 is skipped that frame
(`forEachVisibleMesh`), not dropped. Local tracks (global sequence -1) sample the owning model's
playing sequence/time; a model without skeletal playback loops Stand. Global tracks retain timeline0
and the shared clock. See [[avenging-wrath-material-time]] for the Hold/Decay counterexample.

## Texture Transforms

`M2TextureTransform` (MD20 `0x60`, 60 bytes): translation `M2Track<C3Vector>`, rotation
`M2Track<C4Quaternion>` (four floats, not the compressed bone quaternion) and scaling. The matrix
is rotation then scale about the texture centre (0.5, 0.5), then translation, applied to
(u, v, 0, 1) (`calcTextureAnimationTransform`). Matrix slots are
`textureTransformsLookup[textureTransformComboIndex + {0, 1}]`, `{0, 2}` for Diffuse_T1_Env_T2.
Every batch uses them, single-texture ones included (waterfalls, lava, portals).

`M2Texture.flags` (MD20 `0x50`, 16-byte entries): `0x1` wraps U, `0x2` wraps V; an axis without
its flag clamps to the edge.

## Texture Types

| Type | Source |
|------|--------|
| 0 | Hardcoded FDID (TXID chunk) — e.g. eye reflection |
| 1 | Body skin (composited character texture atlas) |
| 6 | Face/hair replaceable texture |

Type-6 geosets share a single composited 512×512 atlas built from DB2-traced face and hair texture FDIDs.

## Lights

The MD20 header light array starts at `0x108`. Current modern records are 156 bytes: a 16-byte prefix followed by seven 20-byte animation tracks at offsets `0x10`, `0x24`, `0x38`, `0x4c`, `0x60`, `0x74`, and `0x88`. Those tracks are ambient color/intensity, diffuse color/intensity, attenuation start/end, and byte visibility.

`4238519` has two type-1 cauldron point lights and `5149702`/`5140152` each have four lantern point lights. Local tracks sample the owning model sequence; global tracks use their declared global-sequence period. Static M2 attachments retain their authored lights and run the model-default local sequence independently of a parent skeletal player. See [[character-select-lighting-overwrite]] for the asset-backed regression evidence.

## Authored Cameras

For MD20 version 274 inside the `MD21` chunk, the camera array header is at payload offsets `0x110` (count) and `0x114` (offset). The outer chunk's 8-byte header is **not** part of these offsets. A camera record is 116 bytes: signed type and far/near clips at `0x00/0x04/0x08`; position spline track and base at `0x0c/0x20`; target spline track and base at `0x2c/0x40`; roll and FOV spline tracks at `0x4c/0x60`. The spline's first value is an offset added to the position/target base; FOV is a diagonal angle in radians. All coordinates remain raw WoW model-local coordinates.

`m2_camera::parse_camera_snapshot` extracts camera index zero and each track's first key only; it does not evaluate animation. It rejects missing/truncated records or required keys and unsupported MD20 versions rather than inventing FOV defaults. The three cached creation backdrops (`623712`, `623714`, `623716`) each have one type-`-1` camera, with FOV `0.84570783`, near clip `0.22222222`, and far clip `513.91522`. This parser does not yet wire a scene camera.

## Particles

Particle emitter data lives in the MD21 header at offset `0x128` (Cata+ layout, 476-byte stride). Each emitter references a bone index, a texture FDID (from TXID), and carries M2Track fields for emission speed, gravity, lifespan, etc. See [[particle-system]] for the renderer details and known limitations.

## Sources

- WebWowViewerCpp `1a8cccb`: `wowViewerLib/src/engine/objects/m2/m2Object.cpp`, `m2Helpers/M2MeshBufferUpdater.cpp`, `managers/animationManager.cpp`, `shaders/slang/common/commonM2Material.slang`, `bindless/m2/m2shader_text.slang`

- [wowlib M2 camera records](https://skarndev.github.io/wowlib/python/m2/records/) — versioned camera fields and spline/FOV interpretation
- `world-of-osso/wow-formats/wow-m2/src/m2_camera.rs` — MD20 camera layout/bounds; [client camera fixtures](../../../godot/core/tests/m2_camera_format_fixtures.rs)
- [docs/particle-system.md](../particle-system.md) — M2 particle parser layout, field list, renderer architecture
- [docs/geosets.md](../geosets.md) — geoset groups, bone indices, texture types, HD geoset observations
- [docs/hd-skeleton-status.md](../hd-skeleton-status.md) — external .skel loading, skin index overflow fix, render flags, bone remap
- [Shared format readers](../systems/wow-formats.md) — crate ownership and preserved client namespaces

## See Also

- [[geosets]] — mesh_part_id table, equipment slots, texture type assignments
- [[blp-format]] — texture format loaded for M2 texture units
- [[casc-format]] — how M2 files and their FDID references are resolved
- [[particle-system]] — particle emitter renderer built on M2 parser output
- [[character-select-lighting-overwrite]] — modern M2 light record and runtime ownership evidence
- [[db2-format]] — DB2 tables used to resolve character customization texture FDIDs
