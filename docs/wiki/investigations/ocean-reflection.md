# Opaque-scene water reflections

The boat and the ocean kept the authored waterline; the missing cue was the reflected opaque scene. The stock Water shader used the opaque copy for transmission only.

## Retail evidence

- **VERIFIED (Blizzard UI and Retail 12.1.5.70448 GlobalStrings rows 21626–21629):** Liquid Detail uses `graphicsLiquidDetail` (and `raidGraphicsLiquidDetail` for raid settings). The four tooltips describe no reflection, sky reflection, screen-based reflection, and full reflection, respectively. Mirrored FrameXML maps Low (0) to no reflections, Fair (1) to sky, Medium (2) to screen-based, and High (3) to full. High still uses the `_ULTRA` tooltip token.
- **VERIFIED (DB2 layouts and 12.1.5.70448 export):** `LiquidType.MaterialID` joins `LiquidMaterial.ID`. Ocean (2), WMO Ocean (14) and Slow Water (5) all use material 1 (LVF 0, Flags 1); their *type* flags are respectively 1039, 1551 and 15. Magma and Slow Slime both use material 2 (LVF 1, Flags 0). The `0x400` type bit correlates with seven named ocean rows in this export; it is not a verified reflection-enable bit.
- **VERIFIED (sampled ADT bytes and offline client evidence):** MH2O stores the liquid type alongside a vertex-format/object selector. Both sampled coasts are type 2 with sentinel 42 and depth-only LVF 2. **VERIFIED for historical build 15890 only:** `LiquidMaterial.Flags` bit 0 selects the transparent draw list. Water and Mercury sample the blurred scene buffer for screen-based reflection and the blurred mirrored buffer for real reflection. The renderer selects a nearby plane for real reflection at detail ≥3 with `reflectionMode` enabled.
- **VERIFIED (DB2 and 12.1.5.70688 native read):** `LiquidObject.Reflection` is a separate field; the definition factory reads it for authored objects, but the shared Ocean/WMO Ocean paths bypass that lookup. In the 70448 export, the set field affects 105 rows (98 Mercury Water, seven Slow Water); it cannot be required for the sampled sentinel-42 ocean. **UNVERIFIED:** the current Retail bit and override meanings, permutations outside the observed Water/Mercury families, the current full-reflection render schedule, and the Liquid Detail tier in the reference screenshot.
- **VERIFIED (image only):** the linked Retail Bravery reference shows a reflection at the hull. **VERIFIED (Westfall source measurements and ray probes):** the ocean and hull origin are both at z=0; the lowest indexed hull vertex is 7.16 yd below the waterline. A draft change is not needed to produce the reflection.

## Engine adaptation

- `Water Scene Reflections` is enabled by default and can be disabled independently through the setting saved in `graphics.waterSceneReflections`. It adapts the screen-based tier, not every Liquid Detail feature. One counted global write per change avoids material walks, and all newly streamed materials read the same setting.
- The shared terrain/WMO Water path binds eligibility from materials 1 and 3 with the transparent bit set. This includes ordinary exterior water as well as ocean variants; interior WMO, debug fallbacks, and other shader families do not get this new effect. Mercury keeps its existing authored approximation. Forever Material130, including its optional PBR renderer and Type 5 fallback, is not changed.
- The shader traces a short ray against the opaque reverse-Z depth copy already used by refraction. It refines only a crossing, rejects foreground jumps and submerged hits, and fades at the screen and distance limits. A hit blends opaque scene color by Fresnel using a lightly rippled normal; a miss leaves the old color. There is no extra scene render, change to opacity/geometry, or object-specific routing. Transparent or off-screen objects are not in the opaque copy. The exact Retail kernel and its fallback sources are not claimed.

## Windows release proof — 2026-11-18

**VERIFIED (offline Forever world preview):** the native Windows worker built `3472dbab4` in release mode. Its pinned Godot Vulkan template rendered the actual Azeroth terrain and scenery at 1920×1080 on the RTX 4070 Ti. There was no realm connection or live player. A private copy of the harbour `obj0` placed Bravery WMO 116317 at TaxiPath 967 node 5, z=0, with a heading from the neighboring nodes. No transport code or authored sea heights changed. The preview holds the camera, noon light and material clock fixed once terrain and placements are ready. Both benchmark poses reported zero terrain and scenery placement failures.

**VERIFIED (four 300-frame segments per state, same build and scene, interleaved Off/On; VSync and FPS cap off, MSAA 4×):** the GPU column is median viewport GPU time; FPS uses the reciprocal of median frame time, and 1% low uses the reciprocal of the 99th-percentile frame time. The frame rate is for this offline fixture, not live-world performance. Visible draw counts were identical per pose.

| Pose | Median FPS off → on | 1% low off → on | Median GPU ms off → on | Visible draws |
|---|---:|---:|---:|---:|
| Stormwind harbour | 63.4 → 63.0 | 40.3 → 40.4 | 6.566 → 6.721 (+0.16) | 9,984 |
| Westfall coast | 242.3 → 235.1 | 174.5 → 170.8 | 1.434 → 1.484 (+0.05) | 3,704 |

**VERIFIED (rendered pixels):** the enabled frames add a reflected hull, dock posts and the Westfall reefs without changing the object's waterline. The GPU regression detects 289 red-gain pixels where an opaque box should reflect and requires exact ineligible, interior and submerged-miss controls. The DB2 liquid tests passed 22/22; the saved-option and Options apply/reset tests each passed 1/1. Matched full frames, nearest-neighbor 3× crops, timing samples and hashes are in `/syncthing/AgentShared/2026-11-18/ocean-reflection/`.

## Sources

- [Blizzard Retail Graphics.lua (FrameXML mirror)](https://github.com/Gethe/wow-ui-source/blob/live/Interface/AddOns/Blizzard_SettingsDefinitions_Shared/Graphics.lua), `GetLiquidDetailOptions`; local CASC export `data/db2/12.1.5.70448/GlobalStrings.csv`.
- wowdev: [ADT/v18, MH2O](https://wowdev.wiki/ADT/v18#mh2o_chunk) for layout; the [TrinityCore map extractor](https://github.com/TrinityCore/TrinityCore/blob/master/src/tools/map_extractor/System.cpp) independently resolves type 2 with selector ≥42 as depth-only. WoWDBDefs [LiquidType](https://github.com/wowdev/WoWDBDefs/blob/master/definitions/LiquidType.dbd), [LiquidMaterial](https://github.com/wowdev/WoWDBDefs/blob/master/definitions/LiquidMaterial.dbd), [LiquidObject](https://github.com/wowdev/WoWDBDefs/blob/master/definitions/LiquidObject.dbd). The field layouts do not decode the reflection flags.
- Local 15890 reconstruction `f535c77546ba`, `LiquidSettingsBank.cpp::UpdateRecord`, `LiquidMaterial.cpp::{CMaterialWater,CMaterialMercury}::SetupRender`, `LiquidRenderer.cpp::{RendererDraw,HasRealReflection}`, `WorldScene.cpp::RenderReflection`; current-build read evidence `work/engine-3d/{G4-liquidtype-floats,LIQ-OBJECT-FALLBACK}.md` in the decompilation corpus.
- [Waterline diagnostics](../../../data/diagnostics/survival-boats-2026-11-18/draft-live-5876/waterline-findings.md), including pose and reference provenance.
- [Godot screen reading, opaque-copy boundary](https://docs.godotengine.org/en/stable/tutorials/shaders/screen-reading_shaders.html#behind-the-scenes).
- Windows samples and test output: `receipts/windows-{harbour,westfall,pixels}/stdout.log` and `receipts/{fps,crop-provenance,revisions,sha256}.json` in the shared folder above.

## See Also

- [[northshire-pale-water]] — upstream Water inputs, transmission and the existing Mercury port.
- [[rebuild-guard]] — guard counts for global shader broadcasts.
