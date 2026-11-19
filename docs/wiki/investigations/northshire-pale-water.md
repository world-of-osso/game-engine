# Northshire pale water

Northshire's streams rendered as flat, pale white-blue sheets. The Godot water shader was the Bevy procedural placeholder. It used a generated normal map, constant base and sky colours, a hard-coded light direction and a fixed 0.08–0.85 alpha. It also never received MH2O vertex depths. Water now ports the retail water material from WebWowViewerCpp `liquidWaterMat.slang` (`calcWaterLiquidMat`), with inputs from DB2 and LightData.

## Causes and fixes

1. **Vertex depths were dropped.** Northshire's layers are LiquidType 5 "Slow Water" through LiquidObject 427. Its LiquidMaterial 1 uses LVF 0: all heights first, then all depth bytes (wowdev MH2O; WebWowViewerCpp `LiquidDataGetters.h` `getLiquidDepth`). The parser read only the heights, so every vertex got depth 1.0. `adt_tex_water.rs` now also reads the depths. Tile 32_48 has depths from 0 to 80, and depth 0 is authored on dry cells.
2. **No LiquidType material.** Colours and normals were constants. `scripts/export_db2_csv.py` now exports LiquidType, LiquidObject, LiquidMaterial and LiquidTypeXTexture from local CASC 12.1.0.69933. `game_engine_core::liquid_data::LiquidCatalog` resolves each layer following `LiquidMaterialManager.cpp`: the object gives the type, the type gives the material and LVF, and the texture slots are filled by `FrameCountTexture`. For type 5 that is slot 2 bump `newoceanbump.blp` (463849), slot 3 foam `waterchop7bw.blp` (317230), and River colours (procedural texture type 1). The shader uses Float[0..17], Coefficient[0..3] and the LiquidObject flow values. Slot 0's 30 `lake_a` frames are not read by the modern water shader.
3. **Wrong colour source.** The shader now uses the LightData RiverClose/Far (or OceanClose/Far) colours at the camera, with LightParams Water/Ocean Shallow/Deep alphas blended across the same LightParams weights (`DayNightLightHolder.cpp:928-937`, `MapSceneRenderer.cpp:194-203`). The specular colour is SunColor. Underwater fog comes from the Light's underwater LightParams slot and is inert when that slot has no keyframes (`MapSceneRenderer.cpp:297-315`).
4. **Wrong blend.** The water now reads Godot's depth and screen textures. The scene behind the water is refracted and underwater-fogged by the water's thickness, then mixed with the lit close/far colour using the depth-cubic alpha. Shore alpha and foam fade over the first yards of thickness, and depth-0 vertices are invisible.

## Zephras Material130 — PBR contract, opt-in (fallback default)

The first product-isolated Zephras catalog resolved1251/1279, but rendered a near-white sheet. The problem was the **material contract**, not shifted columns or lighting units. DBD D1ECEEC9/WDC5 independently place Float[38] at field18,Int[4] at19,Coefficient[4] at20. The old CSV header truncated20 floats; later columns remained correctly name-mapped. Forever exports/native metadata now preserve all38 source floats.

Material130 PBR values Float2=7.85,Float6=60,Float8=26 were fed to legacy Water. Its six named textures are foam high/mid/low/rim/depth/river: foam_low was sampled as a normal, foam_rim as generic foam. Real LightParams7588 has Ocean alpha.75→0, River.5→1; all12 LightData7588 rows have black Ocean/River RGB. Native uniforms match raw rows. The legacy expression extrapolated alpha to.75−.75×7.85=−5.1375, amplifying the refracted scene. A controlled GPU reproduction measured **6.27×** backing gain.

No grounded Material130 shader/FFT contract was found in the audited references (WebWowViewerCpp1a8cccbe, wow.exportc2fd7bde generic preview, noggitb5edce3b legacy water); no PBR math was invented. Main explicitly authorized a **borrowed fallback**: same-product LiquidType5 supplies known legacy params, normal463849 and foam317230. Original source type/material/LVF/flow remain; source38-float metadata is unchanged. Required borrowed rows/slots/files error if absent. Code comment and one diagnostic per type say this is borrowed, not authored PBR. Retire the substitution when a grounded PBR renderer is implemented. Legacy opacity is clamped[0,1].

Proof at4ef4bad0: core3 product/fallback +13 Retail water tests pass; all199 Retail type results unchanged. Importer27/27 plus closure5/5 pass. GPU RED→GREEN backing gain **6.27×→.98×**, with correct borrowed normal pixels and Float2=1. Own local extension79773870…/fixture/CLI build passed and hashes were verified before GREEN/captures. [Ledger](../../../target/zephras-water-white/ledger.md) retains commands, revisions, raw/bound inputs, flags, decoded textures and reference audit.

Matched camera/light captures under `data/diagnostics/zephras-water-white/`: `before-zephras-liquid-coast.png` shows the near-white sheet; `zephras-coast-after.png` shows blue-gray refracted water, shore and foam; `retail-coast-after.png` shows a normal-lit Kul Tiras33_30 ocean/rock shore. Both matched runs exit0 with zero engine errors/missing types; Zephras has exactly one borrowed warning for1251 and one for1279, Retail none. **This fixes demonstrated amplification/input misuse, not PBR appearance/FFT/animation parity.** Object queues remain unfinished; no settled-world/gameplay claim. Cages stopped/released.

**Opt-in 2026-11-05; fallback remains the default.** The authored PBR path is incomplete (procedural depth texture G12 and the PBRWater prepass), and it is visibly worse than the fallback when enabled, so `GAME_ENGINE_PBR_WATER=1` opts in and the same-product LiquidType 5 fallback stays default until those inputs exist. Forever Material 130 is class `Liquid::LiquidTypePBRWater` (decompilation EF1), not the Retail Water family. Its program family is the Forever-only 256-permutation uber bundle **2977157** (DX6 2990839; INFERRED family, other bundles excluded by signature) with a separate `PBRWater Prepass` (64 sampler-less permutations, own target and constant buffer). The six authored masks are LiquidTypeXTexture rows in order foam high/mid/low/rim/depth/river (FDIDs 7475833, 7475835, 7475834, 7475836, 7660147, 7480794); all are near-white raw-BGRA coverage masks with alpha, not colour maps. EF2 proves all 38 floats are copied verbatim into a CPU-assembled batch: `(1-Color0.rgb, Float_0)`, `Float_3..6`, `(Color1.rgb, Float_2)`, `(Color2.rgb, Float_1)`, then `Float_7..25` with `+0x60=Float_15`, `+0x64=Float_19`; `Float_26..37`, Int and Coefficient are unused. The fade pair is hard-coded 100000/50000 and the depth source is a procedural engine texture, so `Float_11` is **not** the PBR fade scale and no bottom-height bake feeds the PBR path.

The opt-in path binds all six masks, the batch and the authored row colours (`liquid_pbr_water.gdshader`, `LiquidShader::PbrWater`). `LightData7588`'s Ocean/River RGB is black, so the row `Color` fields supply the water colour; the River alpha pair supplies opacity. The batch-word → cb-register hop and the uber's unit → t-register map are unpublished, so those hops and the foam/alpha weighting are labelled **ADAPTED**. Evidence: `data/diagnostics/forever-pbr-water-2026-11-05/`; default-path comparison captures `/syncthing/AgentShared/2026-11-05/forever-pbr-water/` (`zephras-coast-master-vs-tip.png`, `northshire-master-vs-tip.png`; master left, tip right). GPU fixture `godot/tests/pbr_water_pixels.gd` PASSes binding, foam-weight and row-colour checks; core `forever_liquids` pins the fallback, the six-slot order, all 38 floats and the EF2 batch.

Retail water stays at master's depth-byte shader and reads its shore from the view-depth prepass. The refuted `liquid_shore::ShoreDepthMap` module and its WMO bake are deleted (2026-11-05); a terrain bake with a `1/Float_11` scale was tried and reverted because it made the stream worse and measured vertical ground depth, not water thickness along the view ray.

## Neltharus Forge lava material — 2026-10-31

The Forge lake at the reported pose belongs to Neltharus root 4329056, group 8 (4334603). Its MOGP liquid value resolves to **LiquidType 1192**, not WMO Magma 19. Retail DB2 12.1.5.70448 names it “10FX - Generic - Lava - Molten - Interior - (0.3 Depth)” and assigns **Material 13**. The current shared catalog maps 13 to the `liquid_fel.gdshader` port, so changing the separate Material 2/4 magma shader alone cannot change this surface. `godot/core/tests/wmo_liquid.rs::neltharus_forge_liquid_resolves_its_authored_material_and_textures` checks the real WMO and DB2 inputs (one test passed).

Type 1192 has texture slots 0–4 FDIDs 3920543, 3888632, 3887333, 3920233, 3920224, plus 30 frames in slot 5 starting with 5186474. Float[0..3] are 0.3, -0.1, 0.03, 0.28; Int[0..3] are 1, 1, 50, 25. The existing WMO material path supplies zero LiquidObject flow; the Fel shader multiplies its scroll speeds by that value. This is observed engine behavior, not proof of Retail's intended WMO flow.

**Reference boundaries.** WebWowViewerCpp `1a8cccbeffc4` `LiquidMaterialManager.cpp` maps Material 13 to `FelLiquidData`/`FelLiquidMaterial`, and 2/4 to magma. Its `wmoGroupObject.cpp::createWaterMeshes` passes object 0; `LiquidMaterialManager.cpp::getLiquidMaterial` then skips the LiquidObject lookup, and `dbStructs.h::LiquidObjectRec` initializes both flow values to zero. This explains the engine's existing behavior, but does not independently prove Retail's Material 13 shader or WMO flow. Type 1192 has five LiquidObject records, including 10949 (direction 10, speed 2) and 11187 (0, 0); selecting one without a WMO reference would be arbitrary. The real-data test checks both. Noggit3 `59e58add8686` uses legacy DBC liquid shaders; solarityclient `00cde39d1406` targets build 12340 and only exposes its water/magma shader families. Neither establishes modern Material 13.

**Blob search.** The Forge group's MLIQ chunk has 48×46 vertices and 47×45 tile bytes; it does not identify the 128×128 maps. The local WebWowViewerCpp ADT header describes MH2O instances, vertex data and chunk attributes but leaves its attributes structure unspecified; its WDT header identifies an all-water flag, not an area map. AreaTable exports LiquidTypeID overrides; WMOAreaTable exports AreaTableID; LiquidObject links LiquidTypeID and LiquidTypeXTexture links texture FDIDs. None of those inspected fields identifies the binary's area blob. This is a bounded negative search, not proof the data is absent.

Retail 70688 binary analysis identifies a global mode selecting `Magma` at zero and `ProcMagma` at nonzero; actual ProcMagma draw bindings and motion remain unknown. It also identifies 128×128 single-channel area depth/alpha maps decoded from an RLE blob, but the blob's origin, its relationship to this surface, and the seam cause are unproven. Do not infer a shore fade or displacement equation from these facts. The existing WebWowViewerCpp shader ports do not establish Retail ProcMagma or ProcFel parity. See [liquid rendering contract](../../specs/liquid-rendering.md).

### Forge shore activation — 2026-11-19

`5372dad08` restored view depth, but the live Fel material still inherited detail 2. The
GPU fixture forced detail 3, so it did not catch the disabled shore at the production
default. Fel now defaults to detail 3 and the fixture measures the fade without overriding
that default. Lower tiers do not execute the depth lookup.

The separate draw is ProcFel after the opaque world, not an extra shore mesh over the base
Fel draw. G6 only examined the low-detail `Fel` programs; G8 §§1–2 and the shader equations
identify `ProcFel` and the in-shader colour mix. G14 corrects the depth-bind threshold: >= 2
makes the shared prepass available, but material 13 reads it at >= 3. In Godot Forward+ the
existing `hint_depth_texture` puts this same draw after the opaque depth copy (`ShaderData::uses_alpha_pass` and
`RenderForwardClustered::_render_scene`); the shader reconstructs view Z with the inverse projection. This adds no client-side material or mesh
updates, texture bake, or render target. Materials 2/4 have no depth bind in G14 and do not
use this fade. Water uses its existing draw unchanged.

Sources: `native-evidence-70688/R-3d-forge-shore-draw.md` §§1–2, 4 and
`R-3d-shore-depth-prepass-source.md` (G14); active Retail `data/db2/12.1.5.70448/LiquidType.csv`,
ID 1192, `Float_11=2.5999999`, used by `LiquidMaterial::fel_params` as `1 / Float_11`.

**VERIFIED (GPU):** The same Forge test failed on the previous default (no blue shore
pixels at any gap) and passed with detail 3: 0.503, 0.081 and 0.000 shore fractions with
backing at 0.2, 0.5 and 12 yd. The grazing view reduces the fraction at the same 0.5 yd gap.
`magma_layers_pixels` passes unchanged pixels at both gaps; `water_material_pixels` passes.

**VERIFIED (live):** Before/after Forever frames and identical 3× crop rectangles are in
`/syncthing/AgentShared/2026-11-19/lava-shore/`. The Halls channel's water/bank crop is
bit-identical (57,750 source pixels, Group22's LeyLine path). The Forge crops match the
same reported platform position reconstructed from the minimap; the orbit is **INFERRED**
from the still image, not an original camera trace. The original missing floor/ceiling is
a separate visibility issue, not part of these before/after renders.

**VERIFIED (FPS sample):** Same private 1080p Linux/Vulkan scene, eight alternating 10 s
windows (ABBA twice), with VSync off. Pooled median FPS 23.54 → 23.24; the second four
windows give 24.38 → 24.68. Median tail GPU sample: 3.299 → 3.302 ms over all windows.
Every sampled window ends at 986 draws and records zero material builds, rebinds or mesh
builds. The broader guard is not green: both variants exceed the existing shader-broadcast
budget, and the first baseline window also records an Arcane-resource UI rebuild burst.
**INFERRED:** There is no repeatable FPS penalty at this pose within this run's noise;
these are not Windows release measurements.

## Retail70688 clean-room corrections — 2026-11-05

Evidence: decompilation handoffs `R-3d-liquid-forge-draw.md` (E1), `R-3d-liquid-depth-alpha-provenance.md` (E3), `R-3d-procmagma-draw.md` (E5), `R-3d-liquidtype-writer.md` (E6), and `R-3d-liquid-assets.md` (G1). E5/E6 override earlier transcriptions, including the preceding historical investigation.

- **Class selection:**1192 remains Material13/Fel;2/4 share the magma class. Unknown type IDs retry same-product LiquidType8 (SlowSlime/Material2), not Material8. Catalog tests check real1192 static FDIDs, all six groups, and zero/missing-id retry with product isolation.
- **Fel (G4 update):** two base groups; detail>=1 emissive/procedural,>=2shore,>=3specular (corrects E1). Float[0..8] are three(scale,phaseDegrees,velocity) triples; phase adds LiquidObject.FlowDirection, velocity multiplies FlowSpeed, translation wraps using integer milliseconds and per-axis period trunc(1000/abs(v)); abs(v)<=1e-5 or>=1000 gives zero. Negative cycles use(0,1],positive[0,1). No source-UV rotation. The extra mirrored pair also uses object direction/speed. A missing LiquidObject row yields zero flow: static WMO1192 is expected. This supersedes61f5dd420's unsupported zero-flow animation adaptation. E5 fixed frame0 remains. The initial port defaulted to detail 2 and left the WVV shore term in place pending G6. G8/G14 supersede its shore bindings and depth gate; there is no user-facing liquid-detail control.
- **Magma:** E5 proves group0 plus one transform at detail0; detail1..4 bind a class-owned flow texture plus groups1..3 and the documented transform set. G1 corrects “generated flow”: the object is created from the authored FDID768431 raw blob, not generated pixels. The existing engine loader already reads exactly1,048,576 bytes into a128x2048 atlas preserving all16 RGBA128x128 planes. Regression checks whole-payload identity. The shader's 16-slice interpolation/cadence is still a WVV approximation; Retail volume-versus-array sampling, exact cadence and low-detail implementation remain unqualified.
- **Assets/builds:** G1 uses70783 rows with70688 code; our active70448 catalog confirms the five static1192 FDIDs3920543/3888632/3887333/3920233/3920224 and30 animation frames starting5186474. No asset publication or path-string substitution was needed. G1's missing-resource dark-grey rule is established upstream; nonzero missing/decode failures remain explicit in this bounded patch.
- **MLLD (G2 update):** map-tile `_lod.adt` only, never WMO liquid. The pinned parser already retains the raw directory as owned bytes. `liquid_lod_data::parse_lod_liquid_maps` now consumes that far-terrain container to return owned source/depth/coverage independent of mesh lifetime. Header: LEflags32,depth-size16,alpha-size16,reserved32; bits0valid/1depthRLE/2alphaRLE. BE16 tokens, run/literal, zero=no-op, finalrun/literal truncated at output capacity. Depth128x128bytes, alpha2048bitmap→0/255; LSB-first expansion matches actual right/bottom border maps. G2's asset measurements infer1/9yd per byte, saturated255=28⅓yd; the client shader conversion is still unlocated. Coverage remains independent of zero depth. No far-LOD liquid renderer consumes the new maps yet; they are not wired to near MH2O/MLIQ.
- **Applicability census:** all90 Neltharus MAID LOD files present; only18 outer tiles(x37 ory36) containMLLD. Pool tile32,32 (4334887) and neighbour4334837 have none. Payload tests4334712/4335067/4335112 reproduce exact right/bottom masks. Therefore these maps cannot repair Forge's WMO lake shoreline.
- **MLIQ correction:** G2's WMO type/flag byte is not a depth scalar; no WMO depth/alpha map exists. A temporary raw-byte-to-vertex-alpha experiment was rejected and reverted before landing. The inspected Forge2208 vertex raw records have byte0constant80 and all2115 tile selectors0, no edge gradient. Constant vertex alpha1 remains. The shore is LiquidType1192's authored texture3, but exact layer-UV/blend equation awaits G4; no new scene-depth fade or guessed constant was landed.
- **G8 shore (landed):** ProcFel's `D = saturate((scene depth − surface depth) / Float_11)` with `t5(TC1.z, 1−D)` and `shore.rgb + (base − shore.rgb)·(D·shore.a)`. `cb1[12]`/`cb1[13]` are bound from the row, so Float_11=2.6 gives a 0.3846/yd scale and a 2.6-yard fade. The material stays opaque and the t16 screen composite is out of scope. Both depths are linear view-space yards. G14 below resolves the t6 binding and supersedes the original G8 GPU probe's shore gate of 2. The Forge capture changes 57,576 px, concentrated on the near edge; the authored shore texture is itself a molten-lava colour map, so the band is a colour variant, not foam.
- **G7 terrain contract (landed):** MH2O layers resolve their own id verbatim, with no 1..20 rewrite and no type-8 retry; a material-column-10 (Fog) row is skipped at the draw. The rewrite and the retry are now WMO-only. Depth bytes stay verbatim (G7 measures 9 per yard, clamped); the shader's depth/255 cubic input is unchanged because G7 does not name a consumer.
- **G7 depth unit and grid placement (verified, 2026-11-05):** rebuilding the emitted water mesh and comparing each vertex against the ADT terrain height (`terrain_height_data::sample_chunk_height`) puts every nonzero depth byte within one quantum (≤0.111 yd = 1/9 yd) of the authored depth on 847 samples of `azeroth_32_48`; every byte-0 shore vertex is within one quantum above ground on 37 samples (byte 0 is also the clamp where the bank sits above the surface). That pins the 1/9-yard unit, the mirrored row→world-X / column→world-Y placement and the height/depth pairing end-to-end (`emitted_depth_bytes_match_terrain_at_nine_units_per_yard`). The draw-side input is `byte/255`, so the 1/9 yd is asset-side only; a shader-side yard conversion would fail the GPU fixture's normalized depth checks.
- **Coverage bits (verified, I2 B.5):** the mask is one bit per 4.1667-yard tile and selects triangles only. A layer with no mask offset marks every tile of its rectangle present (`a_layer_without_a_mask_marks_every_rectangle_tile_present`), and masking tiles away leaves every surviving vertex's position, UV and depth channel bit-identical (`coverage_selects_tiles_and_leaves_authored_vertex_values_untouched`). The engine emits per-tile vertices instead of retail's shared grid; because coverage is binary and never becomes an attribute, that difference has no visible effect. The alpha channel carries the authored depth byte, never coverage.
- **Depth-curve stage resolved (G13, landed):** the cubic is applied exactly once, on the CPU at the draw-vertex write, and stored in `UV2.y`; no water pixel permutation contains it, so the shader consumes the interpolated curved value through its affine mix only. The inputs are `LiquidType.Int_0` and `Coefficient_0..3`: `Int_0 = 0` uses the hard-coded `(0, 255/42, 0, 0)` (saturates at byte 42, 4.67 yd), `Int_0 = 1` is linear, `Int_0 >= 2` uses the row coefficients for `LVF` 0/3, and level-1 magma uses `(0, 1, 0, 1)`. Northshire type 5 (Int_0 = 0) therefore takes the steep constant. `water_material_pixels` proves the curved channel still drives the mix (shallow 0.412 vs deep 0.153 backing response, depth-0 invisible) and the colour equation matches. The Fel/LeyLine/Swamp pixel equations keep their row-coefficient cubic, which their own BLS lanes derived; their shipped rows resolve to a linear or identity curve, so the visible result is unchanged.
- **Flat layers (G13, landed):** a layer without heights (format 2) draws at world y = 0; the mesh builder emits `layer.min_height` for such a layer, which the four sampled depth-only ocean layers store as the header's authored 0.0, and the emitted position already carries the chunk base. So this is a rule with no shipped-data or basis error, not a change: every sampled ocean vertex renders at 0.0 before and after.
- **Shore-detail gate (G14, landed):** ProcFel (material 13) binds the depth register and its shore layer at liquid detail >= 3, not 2; Water, Mercury, LeyLine and the base draw use >= 2; Magma binds none. `forge_liquid_pixels` proves the shore and specular layers at detail 3 and their absence at 2.
- **Forever PBR depth (RF3, landed behind the opt-in):** the PBRWater shading pass binds no scene depth, and `Float_11` is not a fade width. Thickness now comes from the row's own `_depth` art — the element whose path ends in `_depth`, index 4 canonically and 3 in the two swapped rows (1250 ocean, 1296 Darkspear ocean), which the catalog finds by comparing each row's slot-3/slot-4 pair with the modal pair, because our Forever export carries no path table. The six authored masks are bound by role for the PBR shader only (they were previously declared in the shader but never bound). Register 36's hard-coded `(100000/50000, 1.0)` distance pair needs an unpublished per-draw float, so only its unit scale participates (ADAPTED). `pbr_water_pixels` proves the depth mask drives the water (0.32/0.34/0.30 shallow vs 0.008 deep) and the other mask/colour checks still pass.
- **Visible consequence of G13 (measured, Forever, frozen shader clock, state-matched pairs at 1280x720):** with the steep type-5 curve the default water colour mix saturates at 4.67 yd. The Zephras coast changes 59.72% of pixels — the intended saturation, since the middle and lower bands go from 85/113/126 and 58/76/84 to 59/80/88 and 22/30/34 — Crystal Lake 2.51%, and the Northshire stream 0.01%. Lake water coverage is identical before and after (10.93% of the frame against a liquid-free frame), so the curve changes shading, not coverage. The first run of these measurements was invalid: the lake pose put the eye 1.97 yd inside the terrain and the harness captured while roots still streamed; see [liquid capture determinism](#liquid-capture-determinism-and-the-g13-re-measurement--2026-11-05). G13 records that a standard water row's permutation may not declare the depth interpolant at all (INFERRED), in which case retail's mix would be depth-independent; the engine keeps the depth-driven mix the WVV-derived water equation specifies.
- **Magma families (landed):** BLS shows neither magma nor procmagma binds a shore. Detail 0 is `t0(TC1.xy).rgb` with alpha 1 (now one layer, no noise); detail≥1 keeps the noise-weighted three-layer chain. ProcMagma's interpolated UV planes, per-draw slice and baseline colour remain unavailable in the engine's one-UV liquid vertex format.
- **Shore depth (resolved, landed):** the stage-6 input is colour target 0 of the world depth prepass, holding the opaque surface's **view-space Z** and sampled at the pixel's own screen position. `D = saturate((z_opaque - z_liquid) / Float_11)` is therefore water thickness along the view ray, 0 where the opaque world meets the surface and 1 after `Float_11` yards; it is view-dependent by design. GPU proof: with the opaque backing 0.2 / 0.5 / 12 yd below the liquid the shore fraction is 0.503 / 0.078 / 0.000, and at a fixed 0.5 yd separation a steep view gives 0.078 against 0.000 for a grazing one. The Forge capture shows the bright shore band at the platform/lava contact; the skyward edge stays hard because there is no opaque geometry behind it.
- **Water family shore (landed):** `water.gdshader` now reads the same screen-position view-depth sample and the same `Float_11` width, so `alpha = saturate(thickness / Float_11)` and the foam fade is its complement; the fresnel-widened `smoothstep` over the invented 1.2 constant is gone. Northshire LiquidType 5 carries Float_11 = 0.2 yd, so the transparency band is 20 cm and the eye sees a crisp bank edge. GPU `water_material_pixels` proves the fade is inside that width (backing at 0.4w shows through 0.789, at 3w 0.443) and its colour/vertex-depth/animation checks still pass. The old fresnel-widened band could saturate the whole surface: from a high, steep Zephras coast pose the water rendered as an opaque near-white sheet that hid the sea bed and ended on a hard tile edge, and the row-driven sample replaces it with translucent water, a visible sea bed and a shore band (Forever-asserted pair, 70.2% of pixels changed against a 7.9% repeat-capture noise floor). The Northshire stream pair stays inside its own noise floor (1.8% changed, 9.1% noise), so no regression there.
- **Depth byte channel (landed, I2 B.4):** retail does not drop the MH2O depth byte. The draw vertex carries it on the second texture pair's second component, and the vertex program forwards it as the depth interpolant (TEXCOORD0.z); the colour attribute is constant white and there is no colour input at all on the liquid draw. The mesh builder now writes the byte to `UV2.y`, keeps the colour white, and every liquid shader reads `vertex_depth = UV2.y`. `water_material_pixels` proves the byte still drives the fade (depth response 0.482 shallow vs 0.386 deep, depth-0 invisible), `liquid_material_pixels` passes with the new channel, and Forever captures at the Zephras coast (0.1% of pixels, under the 7.9% noise floor) and Northshire stream (3.2%, under its 9.1% floor) are unchanged.
- **Terrain fallback greys (verified, I2 A):** dark grey `0x3f3f3f` covers both reachable cases — a tile with no area-LOD layer records (map 2579 tile 13,48: `texture_fdids[6] == 0`, 28 base-layer chunks) and a layer reference that never loads. Mid grey `0x808080` exists only in the area-LOD layer builder for a record with flag bit 0 clear; this engine has no area-LOD layer path, so it cannot appear and no guess is needed. Asserted by `terrain::textures::tests`.
- **Refuted and deleted (bottom-height bake):** the per-surface bottom map measured vertical ground depth and saturated at 37-110 yd on Neltharus. Nothing in the render path used `liquid_shore::ShoreDepthMap`, and the Forever Material130 PBR lane never baked one either, so the module and its five tests were deleted (2026-11-05). The shore is the view-depth prepass only.

G4 proof: real1192 catalog test passes (object10949 flow2/direction10,11187zero,missing65000zero; all18floats preserved). Release GPU object0/11187 each0clock-changed pixels,10949has8582;1000.1vs1000.9ms pixel-identical. Texture perturbations prove shore ignored atdetail1/affects9216pixels at2, specular ignored at2/affects9216at3. Matched `lava-g4-{before,after}{,-later}.png` supersede the zero-flow animation interpretation: static objectlessForge is now expected, not a regression. Before PNGs reuse the earlier release capture with identical rendering inputs/pose; new after uses G4 release binary. Shore colour remains hard-edged; no shoreline parity claim.

Release Linux matched offline production-map captures use Forever (explicit runtime check before every save), Group8 eye(-385,135,520), target(-370,121.2091,470), FOV70. This is the lead-approved real-pool pose, not an exact reconstruction of the user's camera. The captured shore stays opaque and rectangular; the change proves UV motion, not full Retail appearance. Public PNGs: `/syncthing/AgentShared/2026-11-05/liquid-terrain/`. Detailed commands, hashes and residual asset/capture errors live in the liquid-terrain handoff, not this contract.

## Other liquids

Every LiquidMaterial now has its shader, selected as in `LiquidMaterialManager.cpp` `createLiquidMaterial` (`liquid_data::LiquidShader`): 1/3 and unlisted IDs water, 2/4 magma and slime (`liquid_magma.gdshader`, with the 128x128x16 noise volume `xtextures/fx/noise.blob` 768431), 5 mercury, 10 fog, 12 ley line, 13 fel, 14 swamp and 18 azerite (`liquid_<name>.gdshader`, each a port of the matching `liquid*Mat.slang`). Rust binds one uniform contract to all of them: Float[0..17], Coefficient, Color[0..2] as `getFloatFromInt` bytes, Int[0..3], flow, slot frames (`texture_0..5`, advancing one frame per second) and the crossfaded next frame (`texture_next`, Fel/Azerite slot 5 over Float[12] s, Swamp slot 4 over Float[5] s). Azerite also binds 1797551 and 1844666. Fel and Azerite normal maps are BLP pixel format 11, BC5 (`blpFileHeader.h` `PIXEL_BC5 = 11`), now decoded by `blp::decode_rgba`.

LiquidObject vertices use their material's LVF: the parser keeps their bytes and `WaterLayer::decode_object_vertices` re-reads them. Magma objects are LVF 1. LVF 1 and 3 are separate height, UV and depth arrays (wowdev MH2O), no longer interleaved.

## WMO liquids (MLIQ)

WMO group liquids were parsed but never drawn. They now follow WebWowViewerCpp (`game_engine_core::wmo_liquid`, `godot/rust/src/terrain/wmo_liquid.rs`):

- **LiquidType** (`WmoGroupObject::setLiquidType`, `wmoGroupObject.cpp:151-201`): with MOHD flag 0x4 a group liquid n below 21 is `to_wmo_liquid(n - 1)`, any other n a LiquidType ID; without it n below 20 is `to_wmo_liquid(n)`, Green Lava (15) none, the rest n + 1. `to_wmo_liquid` keeps the low two bits: WMO Water 13 (WMO Ocean 14 with MOGP 0x80000), Ocean 14, Magma 19, Slime 20. The material is `LiquidCatalog::liquid_material(type, 0)`, as for MH2O.
- **Tiles.** A tile whose low nibble is 15 is not drawn (`SMOLTile.legacyLiquidType : 4`). The parser masked 0x3F, so tiles 0x1F/0x2F/0x3F/0x7F (e.g. 196 of Blackrock Depths group 043's 899) were drawn as slivers to unused zero-height vertices; it masks 0x0F now.
- **Surface** (`WmoGroupGeom::getWaterVertexBindings`, `wmoGroupGeom.cpp:512-616`): vertex (i, j) at MLIQ corner + 4.1667 yd × (i, j) and its own height, depth 1; triangles (0, 1, 2), (0, 2, 3). Texture coordinates are WMO-local position / 33.33 yd, or for WMO Magma the magma vertex `s, t * 3 / 256`. The liquid shaders take them from the mesh (`mesh_uv`) instead of world position × 0.06.
- **Interior colour.** `isInteriorLightingLit` (interior 0x2000 without exterior 0x8 or exterior-lit 0x40) sets the water shader's `interior`, which makes procedural WMO water (LiquidTypeXTexture Type 2, e.g. WMO Water 13) white (`liquidWaterMat.slang:162-176`).
- The surface is a `Group{g}_Liquid` child of the WMO node, so the placement and portal culling apply. `TerrainObjects` owns one WMO liquid material set, advanced by the shared material clock and relit with the terrain light.

Live (private game-server 2ceae17, UDP 5106, engine `dee54d9d`): the WMO liquid is the 3 × 4-tile WMO Water pool of WMO placement 10544 (`abbeygate01`) beside Northshire Abbey, drawn translucent teal at its MLIQ height, 1.46 yd above the WMO origin; hiding the `Group0_Liquid` node shows the grass under it (`data/diagnostics/avfix-2026-09-30/wmo-liquid/abbeygate/before-after.png`, `sheet.png`). Whether retail shows this pool here is not confirmed: it lies flat over the grass, with no basin. Stormwind's canals are WMO liquid too (groups 107520-107523, liquid 5, 0x7F/0x2F tiles common), but the city's ~16,000 objects had not finished spawning within the capture's time limit, so they were not shot.

Proof: `godot/core/tests/wmo_liquid.rs` (5 tests): the resolution table; interior lighting; Northshire Abbey's gate fountain (`abbeygate01` 108104/108105: MOHD 0x5, liquid 5 → 13, 10 of 12 tiles, tile 0x3F hidden); the Cultists' Quay delve cave (5356285/5533972) as interior WMO Water; magma vertex UVs.

## Proof

- `godot/core/tests/liquid_water.rs` (5 tests): an LVF 0 payload keeps its depths; tile 32_48 depths range 0..>64; LiquidObject 427 resolves to type 5 with its textures, floats and coefficients; ocean colours; Shallow Water wave periods [1.0, 0.4]; an unknown LiquidType is an error. Row-less LiquidObjects: see [above](#liquidobject-ids-without-db2-rows--resolved).
- `godot/tests/water_material_pixels.gd` (GPU) uses the real material at the vineyard stream at noon. It checks five things: deeper vertex depth hides more of the backing (0.48 → 0.39); depth 0 is invisible (response 1.00); backing 60 yd down is fogged (0.44 → 0.33); shallow water over black matches the retail river mix within 0.002; the clock moves 2,274 px. Run with the old shader, it fails the depth-0 check (`data/diagnostics/water-2026-09-30/fixture-red-old-shader.log`).
- `godot/tests/liquid_material_pixels.gd` (GPU) draws every non-water material from its DB2 data: all cover the view and animate over 1000→2333 ms; magma (Searing Gorge LiquidObject 413) and slime are opaque, and magma is lava-coloured (0.56, 0.15, 0.01). Screenshots: `data/diagnostics/water-2026-09-30/liquids/`. In-world magma at Searing Gorge: `data/diagnostics/water-2026-09-30/magma/sheet-gorge.png`.
- `liquid_water.rs` also covers LVF 1/3 arrays, magma/slime resolution and the Searing Gorge tile's 53 magma layers re-read as LVF 1; `blp_tests.rs` covers BC5.
- Before/after Northshire sweeps: `data/diagnostics/water-2026-09-30/{before,after}/`. Streams now show a teal-tinted, refracted stream bed near the camera instead of the opaque pale sheet.

## LiquidObject IDs without DB2 rows — resolved

**Verified: 2026-10-01** (branch `liquidobj`, `99b8bf67`, `01b80006`, `4b0b6d05`).

**Symptom.** Character select at Adventurer's Rest (map 2703, tiles 31_36 FDID 5493433 and 31_37 FDID 5493438) logged 133 `LiquidObject … has no DB2 row` errors and drew no mesh for those layers. The pairs were `(2,42)` ×47, `(5,13134)` ×5, `(5,13136)` ×13, `(5,13137)` ×3, `(81,13138)` ×26 and `(5,13139)` ×39.

**The rows do not exist.** The active 12.1.0.69933 LiquidObject DB2 starts at ID 57 and has no IDs 13103–13141. The earlier evidence, preserved below, matched the DB2 to the active root ContentKey and found no LiquidObject rows in `DBCache.bin` or the three current tmp hotfix containers. Object 42 is the ocean object: a world-wide scan of the 52,882 root ADTs in local CASC found 4,509,101 `(2,42)` layers on 458 maps. On master every one of them was dropped, so no open sea rendered natively.

**Rule 1: LiquidType of a row-less object.** The layer uses its own MH2O `liquid_type`, with no flow. This is WebWowViewerCpp `CSqliteDB::getLiquidObjectData` (`loData.liquidTypeId = fallbackliquidTypeId`) and its default `LiquidObjectRec` flow 0. It matches the data: the world-wide scan found 4,924,089 LiquidObject layers, and only 207 of them differ from their row's `LiquidTypeID`: hellfireraid62 876→869 ×182, devmapg 940→951 ×21, islands11 5→1 ×4. Present rows still decide the type.

**Rule 2: vertex format of LiquidType 2 Ocean.** These layers are flat at sea level (min and max height 0). Their vertex block is absent (3,274,235 layers) or exactly 81 bytes (1,234,866): LVF 2, depths only. LiquidType 2's material 1 says LVF 0, so reading the block that way overran it ("MH2O depthmap needs 81 bytes, has 72"). Sources for the LVF 2 reading:
- wowdev ADT/v18 SMLiquidInstance: "≥ WoD ignores value and assumes both 0.0 for LVF = 2".
- noggit3 `liquid_layer.cpp`: "lvf 2 is only used for flat water at height 0".
- WebWowViewerCpp `LiquidInstance.cpp` `createAdtVertexData` singles out `liquid_type != 2`. WebWowViewerCpp itself still reads the material LVF.

Other oceans on object 42 keep their material's LVF 0 (405-byte blocks, heights 0): Kul Tiras Ocean 947 (148,047 layers), Zandalar 1100 (29,854) and Nazjatar 1142 (15,975). So the rule is keyed on LiquidType 2, not on object 42 (`liquid_data::OCEAN_LIQUID_TYPE`).

**Residue: none.** With both rules, every one of the 4,975,880 MH2O layers resolves its LiquidType and LiquidMaterial, and every vertex block exactly fits its LVF size: 0 omitted, 0 inexact. The 4,703,325 row-less layers fall into 14 pairs:
- the six above;
- `(947,42)`, `(1100,42)` and `(1142,42)`;
- `(1177,9302)` on map 2534, `(877,4050)` in acquisitionhavoc, `(5,13675)` on map 2662, `(5,4137)` in nightmareraid and `(5,1951)` in cotwaroftheancients.

Scanner and merged counts: `data/diagnostics/liquidobj-2026-10-01/{world_scan2.py,merge.py,world_scan2_merged.json}`. 10,079 listfile root paths are not in this build's CASC.

**Proof.**
- `godot/core/tests/liquid_water.rs` lists the six IDs (`OBJECTLESS_PAIRS`). Each must resolve to its MH2O LiquidType's material: water shader, no flow, LVF 2 for ocean and 0 for the rest. The test was RED on master ("LiquidObject 42 has no DB2 row").
- Both Adventurer's Rest tiles: all layers resolve, and every block decodes in its LVF. 133 of the layers are row-less.
- Kul Tiras `kultiras_20_17` (FDID 1422588): all 256 `(947,42)` layers decode as LVF 0, heights 0 and depth 255. This test was RED under the object-42 rule.
- `game-engine-core` is 0 failed (Depot).

**Live** (private server on UDP 5130, master `6f3c6ab7` against `4b0b6d05`):
- Character select logs 133 errors on master and 0 on the branch. `Tile31_36/Water` has 0 meshes on master and 102 (5,954 triangles) on the branch; `Tile31_37/Water` has 6 and 37. The lake under the campsite waterfalls (Godot ≈ −2400, 720, −470) is empty rock on master and water on the branch: `adventurers-rest-lake-pair.png`. The 47 ocean layers lie 400–900 yd under that terrain and are not visible.
- The Stranglethorn coast west of Booty Bay (−14045, 520) logs 1,313 errors on master and 0 on the branch. The sea appears at yaw 180: `stranglethorn-coast-y{0,90,180,270}-pair.png`.
- Northshire has no row-less layers (all `(5,427)`).
- Not live-captured: Kul Tiras and the other maps, which `set-position` cannot reach. The pale look of the ocean is the open water-material work below, not this fix.

### Earlier evidence (2026-10-01, MAIN read-only reports)

- **Content identity.** Active product `wow` is `12.1.0.69933`, build key `dcfc90fffd79ba00406ae46f5f657592`. Local MD5s match the cached root ContentKeys: LiquidObject DB2 1308058 is `a2fc7df6448cecb865e2ca09db835e35`, 5493433 is `9c9f48805fd0f621026828473527d841` and 5493438 is `d9b6adbf952398ee4edfe535ac79e30e`.
- **Table.** The WDC5 has 314 stored records and 7,768 copy pairs; the in-memory export yields 8,082 rows, matching the CSV. Table hash `0xfc2a0dff` is at byte 152.
- **Hotfixes.** Retail `DBCache.bin` (XFTH9, build 69933, SHA-256 `07179f115da6ebfa46e382d912292d85d8b301ae14fc329f17d1b9dea2901301`) has 139,431 records and none for this table hash. The three current-build tmp containers (45,241, 64,874 and 121,713 records) have none either.
- **Sources.** `/tmp/claude/native-charselect-water-provenance.md`, `/tmp/claude/native-liquidobject-copy-records-seam.md`, `/tmp/claude/native-liquidobject-active-content-hotfix.md` and `/tmp/claude/native-liquidobject-hotfix-container-main.md`.

## Open

- **Specular power: unknown for retail.** The shaders use `uExteriorSpecularColor.a = 1.0` from WebWowViewerCpp `MapSceneRenderer.cpp`. Retail's `dx_5_0` water pixel shaders (`procwaterabove.bls` FDID 2977223, `water.bls` 2977281) read the exponent from `cb1[5].w`, a CPU-set constant with no reflection names, so its value is not in the shader. The Wrath 3.3.5 client uses 6.0 (solarityclient `crates/rendering/src/liquid/shader_uniform.rs:159-160`, "Native 8A38B0 uses the constant at 9E8CF8"); that is not retail evidence. With power 1, distant water gets a pale sun-coloured haze.
- Height/artistic `makeFog2`, sun attenuation (`uSunAttenuation`), classic underwater fog and wave animation for Float[16] ≠ 0 (ported, not GPU-tested).

## Liquid capture determinism and the G13 re-measurement — 2026-11-05

The `water_coast_compare` harness decided a capture was ready when one `Water` node existed, so one pose produced 1 to 9 liquid roots per run and saved background wherever the preview had not built a tile. The harness now waits until the `Water` and `MeshInstance3D` counts hold for 60 frames, keeps the capture camera current while the client streams, refuses an eye at or below the terrain surface (the near ground is then culled and the frame shows background instead of the world), draws 30 frames before reading the root viewport (in the same frame as `hide_ui` it returns the UI frame), and aligns the `M2MaterialClock` on a 30 s boundary and freezes it, because the water animation is wall-clock driven and otherwise two runs of one pose differ more than the change under test. Optional `WATER_COAST_MAP`, `WATER_COAST_POINT`, `WATER_COAST_EYE` and `WATER_COAST_HIDE_LIQUIDS` select the pose and a liquid-free reference frame.

**Root cause of the two scene states (resolved): the world-object queue, not lighting.** The preview keeps its object queue idle until the lighting pass adopts the global WMO, so `terrain.pending_count == 0` and a stable mesh count are both true while 10296 doodads are still queued. A capture taken then saves the empty world (`spawned 9`, `pending 10296`, 0 particle pools) and a later one saves the populated world (`spawned 10001`, `pending 0`, 385 pools); the same pose and camera transform differ by 89.02% and the *brighter* frame is the empty one, because the doodads fill the view. `WorldLighting::sync`'s `Ok(None)` early return is unrelated: the lighting state is identical in both runs. The harness now runs the lighting pass once the WDT is loaded (the call returns "Preview lighting requires a loaded WDT" before that) and then requires `world_objects.pending == 0` with a nonzero spawn count before drawing. Ten consecutive lake runs spawn 10001 objects each and differ by at most 0.032%; two coast runs differ by 0.052%. The Northshire stream keeps a 4.8% repeat floor because 14 of 576 40x40 tiles carry animated foliage or particles, not because of a state change. `map 2991` also reports 612 spawn failures out of 2666 objects, deterministic across runs.

**The Crystal Lake sheet was a bad pose.** The earlier pose put the eye at y=64 where `terrain_height_at(-9330, -370)` is 65.97, so the camera sat 1.97 yd inside the hillside: the near ground was culled and the lower 30% of the frame was background, not water. The corrected pose looks from `(-9375, 90, -350)` at `(-9400, 48.64, -450)` (34.35 yd above ground) and water covers 10.93% of the frame (visible frame against `WATER_COAST_HIDE_LIQUIDS=1`), with no uniform background region.

**G13 depth curve, pairs at 1280x720** (measured before the object gate, so both sides of each pair lack the doodads): The coast changes 59.72% of pixels: the curve saturates at byte 42 (4.67 yd), so the middle and lower bands darken from 85/113/126 and 58/76/84 to 59/80/88 and 22/30/34. Crystal Lake changes 2.51%, the Northshire stream 0.01%, and the lake's water coverage is identical before and after (10.93%), so the curve changes shading, not coverage. The coast delta is the intended saturation, not the sheet that the earlier comparison blamed on the commit.

**G13 flat-layer placement.** `build_water_geometry` emits `layer.min_height` for a layer without heights, and the four depth-only (format 2) layers near the lake pose carry the MH2O header's authored `0.0`; the emitted position already includes the chunk base, so there is no absolute-versus-relative error and the `y = 0` rule changes no sampled vertex. Those four layers sit at z around -1066, 550 yd from the pose.

**Literal PBRWater chain behind the opt-in (2026-11-05).** The colour and mask chain now follows the Forever DXBC (`scripts/bls_dump.py 2977157`, permutation 255) line by line instead of the earlier adaptation. Registers: t0 and t1 are sampled with the first vertex texture-coordinate pair (v5.xy, v5.zw) and t2 and t3 with the second (v6.xy, v6.zw); the role order is the row's first four surface elements (high, mid, low, rim — the depth and river elements belong to the depth variant this permutation never reads). Coverage is `2*(t0*t1) + t2.wxyz`: its x component saturated is the alpha coverage and the luminance of yzw is the foam amount, `mask = coverage * dot(stack.yzw, (0.3, 0.59, 0.11))`. The water colour is `t3.rgb * tint * t3.a`, where the row colours are the client-prepared RGB triples (colour 0 already inverted into batch word 0, so no channel swap), and the tint blends colour 1 with the LightData river close colour by the row's first float, which the decompilation identifies as a blend amount against an unpublished per-channel target table (ADAPTED for that table only). The light factor multiplies the colour and every term that builds it saturates, so the factor is an attenuation in 0..1 (see the earlier Zephras note); retail also writes an alpha-to-coverage mask and discards below 0.501961, which the forward renderer replaces with the mask as a blend weight (stated deviation).

Effect at the Zephras coast (1280x720, same state): the water region's standard deviation rises from 11.9/13.8/17.3 to 28.0/30.2/29.7 against the fallback's 30.0/41.6/47.7, the region mean moves from 101/166/202 (flat cyan) to 60/70/65 against the fallback's 44/60/70, and the frame mean goes from 147.5 to 87.8 against the fallback's 82.0, with clipping unchanged at 0.13% against 0.12%. The remaining gap is hue: the fallback reads bluer, the PBR chain slightly green. All six masks measure 0.91-0.96 rgb with 0.18-0.46 alpha, so the coverage signal is in alpha and the colour comes from the tint, which is why the tint choice dominates the hue. The default stays the LiquidType5 fallback pending an eye check of the pair; `pbr_water_pixels` proves the coverage, tint and layer-UV transforms all reach the pixels.


## Product receipts and the coast's 612 missing objects — 2026-11-05

Map 2991 resolves as a Forever map (only the Forever `Map.csv` has it), so its terrain placements request product `wow_classic_beta`. The Zephras coast preview spawned 2054 of 2666 objects and logged 612 failures, every one the same class: `No verified asset receipt for wow_classic_beta FDID <n>.m2` (535), then `.skin` and `.blp` once the models resolved. No failure was a missing file, an unsupported format or a bad FDID mapping: all 60 distinct M2 FDIDs existed on disk as unqualified `data/models/<fdid>.m2` copies, and the 14 that also had a Retail receipt matched those bytes exactly. The receipts were simply unpublished for this product, and the unqualified tree is not a substitute (the product-isolated contract refuses it).

The local install's Forever product row is named `wowf`, which the resolver does not accept, so the sanctioned extraction path could not read it. Pointing the extractor at a staged install root whose only row is the `wowf` build renamed `wow_classic_beta` (`WOW_INSTALL_PATH=/tmp/cb_root`, `WOW_PRODUCT=wow_classic_beta`, build 1.60.1.70790, build key `9006ba69…`, Data symlinked to the real install) reads the same CASC and authenticates each asset. Publication follows the receipt schema (`products/<product>/<build_key>/{models,textures}/<fdid>.<kind>`, `content_key` = the CASC MD5): `cache/model-asset-index-zephras-terrain-20261105.json` carries 181 receipts (60 m2, 60 skin, 61 blp) and `cache/model-asset-index-azeroth-models-20261105.json` carries the 19 Retail FDIDs the Azeroth lake view needed. Iterating the capture and publishing each newly reported FDID converges in four rounds; no receipt duplicates an existing `(product, fdid, kind)` across the 120 worktree and 144 canonical fragments, so index loading stays deterministic.

Result: the coast spawns 2571 of 2571 objects with 0 failures (was 2054 of 2666 with 612), and the lake 10010 of 10010 (was 10001 with 22). The coast frame changes 0.71% because the recovered doodads are small or behind the camera; a lower pose that shows the shore uses the same counts. These are data publications under `data/` (fragments and product files), not a code change.

## See Also

- [[terrain]] — MH2O geometry and streaming
- [[adt-format]] — root MH2O data
- [[db2-format]] — table schemas and decoded records
- [[retail-lighting]] — LightParams blend the water colours use

## Why the literal chain still does not read as water — 2026-11-05

The eye test on the literal port rejected it: uniform khaki caustics, no shore band, no depth gradient toward the deep middle, while the fallback reads as water. The DXBC explains all three, and the second one was a real omission in the port.

**The depth stage was missing.** Permutation 255 does read scene depth. Line 414 samples `t10` (a `texture2d`) at the screen position, line 415 subtracts the fragment's own view depth (`v3.z`), line 416 saturates the gap times a material constant `cb0[23].x`, lines 417-419 take `log`/`mul cb0[23].y`/`exp` (so the gap is raised to a power), and line 420-421 scale it by `cb0[5].x` and a per-vertex attribute `v2.x`. The result multiplies the colour at line 459 and the alpha at line 450. That is the shore gradient: it is a scene-depth gap, not the `LiquidTypeXTexture` `_depth` art. `t16` (a `texture3d`) is a second fade volume read at lines 691 and 822. The port had bound the row's `_depth` art instead and invented a foam cubic, so it could not produce a shore band at all.

**The body colour is not in the shader.** `t3.rgb * tint * t3.a`, with the six authored masks measuring 0.91-0.96 rgb and 0.18-0.46 alpha, is a tint scaled by coverage. The row's own colours for the Zephras pairs (LiquidType 1251 lake, 1279 river, both `MaterialID` 130) decode as `Color_0` = (0.702, 0.859, 0.800) pale mint, `Color_1` = (0.984, 0.875, 0.463) cream, `Color_2` = (0.765, 0.596, 0.298) tan; none is a water blue. The LightData pair the fallback uses has **black rgb and zero alpha** for this view, which is why an opacity probe of the port measured 0 over the water: `mix(scene, lit, 0)` shows the refracted scene, and the surface reads as the bright seabed plus tan foam, exactly the khaki complaint. `Float_2 = 7.85` (the depth-mix coefficient) saturates immediately, `Float_10` = 0.003/0.01 (specular weight), `Float_11` = 0.34/0.10 (a shore width in yards, so the authored band is one or two pixels wide at this pose). The provenance of the water blue is therefore entirely in the unpublished CPU-side tint target table, which is now the outstanding question to the decompilation session together with the permutation-selection bits and the river/ocean colour selection.

**A second port of the depth stage was tried and withdrawn.** Adding the `t10` gap to the port (with the row's `Float_11` as the width and the exponent linear) and weighting the specular by `Float_10` removed the clipping (6.36% to 0.37%) and produced a shore term, but the coast region still measured 94/131/149 against the fallback's 39/53/61, because the body colour is black with zero alpha and the result is the scene plus foam. With the colour source blocked on the unpublished table, the change was reverted and the branch keeps the reviewed literal port; the default stays the fallback.

## Forever-map census: 3203 of 3482 placed models have no receipt — 2026-11-05

The `Map.csv` comparison finds 35 Forever-only maps. Only 33 of their WDTs exist in build 1.60.1.70790 (`test` and `3109` are absent from CASC), and only map 2991's was extracted locally, which is why a preview-run census was not possible. The offline census does not need the terrain rendered, only the placement lists: each WDT's `MAID` chunk holds 8 file data IDs per tile (`root, obj0, obj1, tex0, lod, map_texture, map_normal, minimap`), so the `obj0` FDIDs are read straight out of the WDT without a listfile. Extracting those 922 `_obj0` ADTs (921 landed, 0 failures) gives every doodad and WMO placement in the product.

In these files `MDDF.nameId` and `MODF.nameId` **are the model FileDataID**; there is no `MMDX`/`MMID` indirection (an `_obj0` carries only `MVER`, `MDDF`, `MODF` and empty `MCNK`s). The 27 non-empty maps place 182,990 models and reference 3,482 distinct FDIDs; 3,203 of those FDIDs (159,646 placements, 87%) have no `wow_classic_beta` receipt, against 383 already published for this product. Per map, the largest reference counts are 2832 (19,033), 2959 (15,995), 2807 (14,724), 3021 (14,222) and 2856 (11,338); map 2991, the one with published receipts, places 4,012. Eight WDTs are empty (`ScottTest`, `TEST_01`, `StormwindPrison`, `Collin`, `Monastery`, `test`, `3109`, and 3065 with 6 placements).

These counts cover M2 and WMO references only: skins and textures come from the M2 closure and are not counted. The extraction of the 3,203 missing models is running against the same staged install root and build key as the Zephras receipts; publishing them needs the receipt schema (`products/<product>/<build_key>/{models,textures}/<fdid>.<kind>` plus the index fragment), which is the next step.

## Forever census published: 19,055 receipts, 0 spawn failures on the verified maps — 2026-11-05

The three thousand two hundred and three placed Forever models without receipts are published, with their closure. `scripts/publish_forever_census.py` walks the M2/WMO dependency graph with `asset_closure.RawByteGraph` (the audit's own read-only parser), extracts every missing FDID from the local CASC through the installed `casc-local`, repeats until the frontier stops moving, and then writes one index fragment. It is deterministic: the same inputs produce the same receipt list, ordered by kind and FDID.

Rounds and result: 16,375 assets (13,173 missing) → 20,011 assets (3,645 missing) → 20,011 assets (9 missing, a fixed point). Published 19,055 receipts for build 1.60.1.70790 (`9006ba6948388dd0d4a0578e64b8a92e`): 4,215 m2, 5,090 skin, 6,449 blp, 3,300 wmo, 1 anim, 904.4 MiB. 947 further assets were already covered by earlier fragments and were skipped, so the loader sees no duplicate `(product, fdid, kind)` across all 121 index files. Every published file was re-hashed against its receipt: 0 missing, 0 mismatches.

The nine remaining FDIDs are one class, absent from the build itself: 192262, 194853, 243074, 243154, 243158, 243166, 243169, 243172, 603672. They belong to WMO doodad sets whose bytes this build does not ship; no bytes were taken from another product.

`godot/tests/world_object_census.gd` is the verification harness. It previews one map pose, runs the lighting pass, waits for the object queue to drain, hides the UI (reading the root viewport without that returns the interface frame, identical for every pose), draws 30 frames, and reports `spawned`, `failures`, `pending` and the parsed tile count; `WATER_CENSUS_EYE` overrides the camera offset. Toggling the fragment out of `data/cache` gives the "before" state, because the product-isolated contract refuses the bytes without a receipt.

| map | placements | before | after |
|---|---|---|---|
| 2832 | 19,033 | 140 spawned, 969 failed | 1109 spawned, 0 failed |
| 2959 | 15,995 | 1336 spawned, 5590 failed | 5311 spawned, 0 failed |
| 2980 | 10,681 | 1627 spawned, 7459 failed | 4159 spawned, 0 failed |

Two limitations. First, four of the Forever maps (`2807`, `3021`, `2853`, `2998`) stream zero or one tile in the preview at every pose derived from their MAID data, so no object counts or useful frame could be taken there; the pose derivation is the same one that works for 2991, 2832, 2959 and 2980, so the cause is in the map's streaming state, not in the arithmetic. Second, map 2832 renders a uniform frame at every pose tried even though its counts move from 140/969 to 1109/0, so its before/after images are not reviewable; only 2959 and 2980 produced visible pairs.

## Black terrain and black trees on the Forever maps were the harness, not the content — 2026-11-05

Two defects in the census captures had one cause. `world_object_census.gd` never called `preview_world_lighting`: the preview adopts the map's light only when that pass runs, and without it `scene_light` stays unset, so the terrain material and the M2 materials read an ambient of zero. Terrain and trees then draw as black silhouettes while anything with its own material light stays visible, which reads exactly like missing textures. With the pass added, map 2980 goes from 75.8% of its pixels below 12/255 to 0.0%, and map 2959 from 22.7% to 0.2%; the counts are unchanged (2980 4159 spawned / 0 failed, 2959 4950 spawned / 0 failed).

The terrain-texture census was run anyway, because the ADT `_tex0` layers name BLPs that no receipt covered: 185 distinct texture FDIDs across the 33 Forever maps, 184 of them unreceipted. They are published as their own fragment (`model-asset-index-forever-terrain-textures-20261105.json`, 182 receipts, 18.0 MiB) — but the render did not change, because the terrain texture path does not use model receipts: `terrain/textures.rs` resolves each BLP through `CascListfileResolver::ensure_cached_checked` into `data/textures/<fdid>.blp`, and those files were already present. So the receipts close a coverage gap, not the black terrain.

Tree silhouettes were not a texture gap either: of the 461 M2s placed on map 2959, every TXID texture they reference already had a receipt (four M2 files were missing, not their textures).

## Why five Forever maps never stream a tile — 2026-11-05

`preview_world_map` derives the streaming tile from `bevy_to_tile_coords(position.x, position.z)`, i.e. `row = 32 + z / 533.33` and `col = 32 - x / 533.33`, so the point must carry the WoW world coordinate in Godot's z. Even with poses derived that way from each WDT's `MAIN`-active tiles, and with the root and `_tex0` ADT files present, maps 2807, 3021, 2853, 2998 and 2832 report `world_attached: false` with `parsed_tiles: []` and `failures: []` — the preview never queues a tile, so nothing is attempted and no error is raised. Maps 2991, 2959 and 2980 stream normally with the same arithmetic, which rules out the pose maths, the tile data and the receipts; the difference is in those maps' streaming state and is not yet located.

## The two "identical" Forever frames, and the black pond — 2026-11-05

The 2959 and 2980 captures are not crossed files. Each run reports its own map directory and pose, and each loads its own WDT and root ADTs (2959 tile `(33,32)` is FDID 6983090, 2980's is 7095904; the bytes differ). What makes the frames look alike is that the two maps are variants of one zone: 2980's 16 `MAIN`-active tiles are a subset of 2959's coordinates, so the same hillside is on both. The earlier 2959 frame was a city because that pose was tile `(31,31)`; the later one stood on tile `(33,32)`, the tile with the most doodads. The city view is `map-2959-city-fallback.jpg`, and it contains no near-black region at all (0.0% of pixels below 12/255).

The black pond belongs to the hillside pose. Two candidate causes remain open, and the evidence narrows it to the liquid path rather than the terrain: map 2959 logs two `Material130` fallback selections (LiquidType 12xx) and 73 `MH2O ... liquid layer (2, 42): Forever LiquidObject 42 has no DB2 row` drops, while 2980 logs 42 of those drops and no fallback selection. Object 42 is the ocean object that intentionally has no DB2 row, and the terrain path drops those layers instead of mapping them. The fallback water colour then comes from LightData, where 3,752 of the 5,607 Forever rows carry zero Ocean/River colour, which draws a black surface. Forcing the PBR path (row colours) changed only 0.13% of the city frame's pixels, so at that pose neither path is visibly wrong — the pond's own MH2O layer and LiquidData row still need to be dumped to close this.

## MH2O `LiquidObject` is a hybrid, and we were dropping every Forever sea — 2026-11-05

The decompilation (build 70707) settles the field: below 42 the value **is** the vertex format and is used literally with no lookup; exactly 42 is a **sentinel** meaning "no overridden vertex format", never looked up; above 42 it is a real key whose miss yields an all-zero flow record. For the sentinel the format comes from the layer's LiquidType with one hard-coded override — LiquidType 2 (Ocean) forces format 2, ignoring LiquidMaterial 1's LVF 0 — and that format draws a flat grid at `0 - baseZ` over the full 8x8 grid, ignoring the layer rectangle. The shared type-8 retry fires only when the LiquidType row itself is missing.

Our Forever path returned an error for any object at or above 42 without a row, so every ocean layer was dropped: 73 on map 2959 and 42 on map 2980. It now applies the hybrid rule (and the Retail path uses the same code), which removes all 73 and 42 drops with the object counts unchanged (2959 4950 spawned, 2980 4159 spawned, both 0 failures). `liquid_object_is_a_hybrid_of_format_key_and_sentinel` pins the three cases; `forever_ocean_object_42_takes_the_layer_liquid_type` pins ocean 42 to LiquidType 2, format 2, zero flow.

## The capture harness was running the wrong `.so` — 2026-11-05

Every preview capture today loaded `target/release/libgame_engine_godot.so`, not the debug library the builds produce: the pinned Godot is a *release* template, so `linux.release.x86_64` in `game_engine.gdextension` wins. Proof: `grep libgame_engine_godot /proc/<pid>/maps` on a running capture shows the release path. That is why a rebuilt debug library appeared to have no effect, and why `terrain_state()` looked unchanged after adding keys to it.

The release path cannot be rebuilt in this tree: `cargo build --release` fails with four `no method named census_clear/census_prepare/census_start` errors in `spell_effects::SpellEffects`, so the release artefact was from 11:48 and predated every change made today. Copying the debug library over the release path is the local verification workaround used for the object-42 capture; the real fix is to make those `census_*` methods available in release or to stop shipping a release-only template.

## LightData's water colours are dead data — 2026-11-05

The client never reads `OceanCloseColor`, `OceanFarColor`, `RiverCloseColor` or `RiverFarColor`: there is no reader, no zero test, no default and no inheritance, and all 5,607 rows carry alpha 0 because the columns are `0x00RRGGBB`. Our fallback water still sources its close/far pair from those columns, so a zone on an all-zero row (410 of 837 light-parameter profiles) draws black water. Our alpha is not the trap — it comes from LightParams, not from the colour word — which is why the surface reads black rather than invisible. The colours are being removed from the water path once the material-1 colour source is known; the PBR path already uses the LiquidType row's own triple.

## Release-library A/B, and where the silent non-attachment actually lives — 2026-11-05

Master fixed the release build (`spell_effects::census_*` is no longer debug-only), so the object-42 change is now measured on real release artefacts. Building `db1116922` and the rebased fix separately gives two libraries that differ only by that change: the pre-fix library still contains the `Forever LiquidObject` error string, the post-fix one does not. Chatting the pose `(-800, 100, 266.7)` through both, with `/proc/<pid>/maps` confirming `target/release/libgame_engine_godot.so` each time: map 2959 drops 73 ocean layers before and 0 after, map 2980 42 before and 0 after, with object counts unchanged (4950 and 4159 spawned, 0 failures, 6 and 5 tiles). The debug library copied over the release path has been removed; the release artefact now matches the branch.

The silent non-attachment is located but not fixed. `StreamedTerrain::queue_tile` returns `Ok(())` without a word when the requested tile is not in `wdt.tiles.active`, and the two sides use opposite tuple orders: the streaming side passes `(row, col)` from `bevy_to_tile_coords`, while `WdtTiles::active` is filled as `(index % 64, index / 64)` — `(col, row)`. Maps whose active block is symmetric about the diagonal (2959, 2980, 2991) match by accident; 3021, 2807, 2853, 2998 and 2832 never do, and the preview reports `world_attached` with no tiles, no failures and no error. Adding the transposed containment test did **not** change the behaviour on those five maps, so the transposition is not the whole story and that change was reverted rather than landed. The diagnostic fields (`pending_map`, `pending_tiles`, `global_wmo_present`) also identified the state: the map request completes, the WDT reports no global WMO, and no tile is ever queued — so the remaining question is which coordinate convention reaches `queue_tile` for those maps.

## Legacy water colour is an environment record, not LightData — 2026-11-05

Material-1 water reads two colour records from the per-view environment object — `{ 0xAARRGGBB colour, an int, three floats }`, one of two offset pairs chosen by a runtime predicate (ocean vs river, INFERRED), converted by bytes 2,1,0,3 over 255 with alpha included and staged into five constant slots. LightData's four water colours are not read by the client at all, and our pipeline's alpha comes from LightParams rather than the `0x00RRGGBB` word, which is why a zero row renders as a black surface instead of as nothing. Who fills those environment records per view is still unknown, so the fallback keeps its current behaviour and the gap is recorded rather than papered over with an invented colour.

## The census harness inverted the tile axes — 2026-11-05

Symptom: the five Forever instance maps (3021, 2807, 2832, 2853, 2998) loaded no terrain, with no failure and no rejection line at all.

The confirmed fact first. `bevy_to_tile_coords` returns `(row, col)` — `row = floor((32 + bz) / 533.33)`, `col = floor((32 - bx) / 533.33)` — and that tuple is the same order as the ADT file name, `{map}_{row}_{col}`, and the same order as `WdtTiles::active`, which stores `(index % 64, index / 64)`. Two independent proofs: `azeroth_32_48.adt`'s first KNCM position is `x = -8533.33, z = 233`, which is tile `(row 32, col 48)`; and the untouched streamer loads Stormwind (pose `(-8800, 266.7)`) as 9 tiles and 6487 objects.

The bug was in the census harness, not the streamer. Its pose inversion read `best.x` as the column and `best.y` as the row, and MAIN stores `(row, col)`, so every snapped pose landed on the transposed tile. `queue_tile` then rejected it — silently, because a rejection is a legitimate outcome for an unauthored slot.

That produced two misleading results. First, a one-sided change that swapped the active-set comparison made the transposed poses stream, which looked like a fix. Second, the same change with `file_ids(second, first)` and an unswapped named stem loaded another region's ADT into the slot, so the terrain rendered as separate sheets at different heights with gaps of sky between them — visible in the earlier `map-2807` capture. Retail maps rejected the same way once the harness posed them, which is what exposed the harness as the culprit rather than the streamer.

Fix: the harness inverts the real formula, `x = (31.5 - best.y) * 533.33` and `z = (best.x - 31.5) * 533.33`. `streaming.rs` keeps only the diagnostic — a once-per-map rejection warning gated by `rejected_reported` — and no ordering change.

Standing proof in the harness and the suite: `WORLD_CENSUS_PLACEMENT` requires every parsed tile's file stem to equal the slot it was placed in, and `core/tests/adt_tile_seams.rs` requires two adjacent ADTs to agree on every shared world X/Z vertex (129 shared vertices, maximum height difference 0.0).

`StormwindJail` (map 34) is a WMO instance: its WDT carries `global_wmo_fdid` 108631 and no MAIN tiles, so the correct result there is zero tiles, not a load.

## Retail receipts: skin-only gaps at Orgrimmar — 2026-11-05

Retail objects fail the same way as the Forever maps, but with a different shape. At Orgrimmar the census reported 21 failures of the form `model 201781: No verified asset receipt for wow FDID 507146.skin`: the M2 itself is published, only its `skin` is not. Stormwind had none, so the gap is per-model, not per-product.

The retail product the client actually resolves is `wow` build `12.1.5.70783`, key `bc493ecb2898766c0f8947a99b4b3d65`, installed under `/syncthing/World of Warcraft` — not the `/mnt/c` root that [casc extraction](../../casc-extraction.md) recorded for retail. Nine other `wow` build keys and their caches are present, so the key must be selected explicitly.

`scripts/publish_forever_census.py` now takes `--product`, `--build` and `--build-key` instead of hard-coding the Forever values; the staging tree seeds the closure, so extracting the failing M2s into `models/` is enough to pull in every skin, texture and animation they name. Orgrimmar's thirty failing models published 53 receipts (36 skin, 17 blp, 4.7 MiB) and the same two poses then reported 0 failures, up from 21 and 97.

## The 2959 hillside pond is legacy material-1 water whose colour inputs are all zero — 2026-11-05

Pose `(-800, 100, 266.7)` (tile `row 32, col 33` of map 2959) draws 147 MH2O layers. Four of them cover the black pond: chunks 104, 105, 120 and 121, spanning `x [-795.8, -754.2]`, `z [266.7, 316.7]`, all at `y = 14.7`.

A temporary layer print in `WaterState::layer_mesh` (removed before commit) dumped the row for those layers:

```
liquid_type   = 5
liquid_object = 17921        (>= 42, so a real LiquidObject key, not the ocean sentinel)
material_id   = 1            (legacy water)
LVF           = 0            (legacy vertex format)
shader        = Water        (water.gdshader, not the PBR program)
depth_curve   = [0.0, 6.0714, 0.0, 0.0]
colors        = [[0,0,0], [0,0,0], [0,0,0]]
texture_slots = [[219901..219930], [0], [463849], [317230], [], []]
```

`water.gdshader` does not read `liquid_color_*`. It picks `close_color`/`far_color` from the `river_*` or `ocean_*` globals by `color_source` (`WaterColorSource::Ocean` for LiquidType 5) and computes `lit_water = water_color.rgb * surface_light`. A second temporary print at the global-parameter write showed what those globals hold on this map:

```
river = [0,0,0,0.5] / [0,0,0,1.0]
ocean = [0,0,0,0.75] / [0,0,0,1.0]
```

Every RGB channel is zero; only the alpha differs. So `water_color.rgb` is black, `lit_water` contributes nothing, and the surface is the specular and foam terms alone over zero albedo — the black pond. The LiquidType row's own colour triple is zero too, and the per-view environment-record writer that supplies the real colour is still untraced, so there is nothing to substitute. This is the same gap for every legacy material-1 surface on the map, not a property of the pond: the neighbouring ocean layers (`liquid_type 2`, `liquid_object 42`, `LVF 2`) bind the same black `ocean_*` pair.

Conclusion: the pond is not a rendering bug to fix in the liquid path. It closes when the environment-record water colour is read.

## Liquid colour now comes from the authored row — 2026-11-05

The black water was a data-binding bug, not a shading one. `WaterLight` took its four colours from the zone sample of the `LightData` rows, and the Forever DB2 (1.60.1.70205 and .70338 agree) leaves `OceanCloseColor`, `OceanFarColor`, `RiverCloseColor` and `RiverFarColor` at **zero on every zone slot** for maps 0, 1 and 2959; the only row that authors them is the Light's fixed record slot, LightParams 7570: close `0x001E303E`, far `0x00001317`. So `river_*`/`ocean_*` bound RGB `[0,0,0]` with alpha only, and every legacy material-1 surface drew specular and foam over black. Retail is different: its zone rows do author water colour (Elwynn's Light slot 0, LightParams 12, `0x213E2F`).

`LightingCatalog::water_colors` now fills only the channels the zone sample leaves at zero, from the Light's fixed row (`LightParamsSlot::Death`, record 4 of the eight the environment block copies, `ENV-RECORD-WRITER.md` §2.1). A colour that is zero in both stays zero and is reported, never replaced by an invented default. `GAME_ENGINE_WATER_DEBUG=1` logs the four bound colours and their source.

Measured on the release library, before = master `fcc1feac3` lighting, after = the fix, same poses:

| case | before | after |
|---|---|---|
| 2959 ocean, uniform | `river [0,0,0,0.5]/[0,0,0,1] ocean [0,0,0,0.75]/[0,0,0,1]` | `river [0.1176,0.1882,0.2431,0.5]/[0,0.0745,0.0902,1]`, ocean likewise at 0.75/1 |
| 2959 ocean, pixels | 3520 near-black of 921,600 | 943 near-black, 4.01% of the frame changed |
| 2959 pond, pixels | 15 near-black | 34, 1.82% changed (the pond is a small part of that framing) |
| retail Elwynn lake | 6302 objects, 2 failures | identical, 16 pixels differ of 921,600 |

The pond close-up could not be framed: `capture-water.gd` refuses the pose (no Water node at the lookup point) and the census harness's camera at 60 yd frames hillside rather than the 40×50 yd pond, so the pond evidence is the uniform log plus a small pixel delta. The ocean case carries the visual proof.

`retail_water_keeps_the_zone_colour` pins the retail path: the bound colour equals the zone sample exactly. `forever_water_colours_come_from_the_authored_fixed_row` pins the Forever values to `0x001E303E`/`0x00001317`.

