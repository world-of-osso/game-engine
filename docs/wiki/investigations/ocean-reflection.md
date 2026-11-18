# Opaque-scene water reflections

The boat and the ocean kept the authored waterline; the missing cue was the reflected opaque scene. The stock Water shader used the opaque copy for transmission only.

## Retail evidence

- **VERIFIED (Blizzard UI and Retail 12.1.5.70448 GlobalStrings rows 21626–21629):** Liquid Detail uses `graphicsLiquidDetail` (and `raidGraphicsLiquidDetail` for raid settings). The four tooltips describe no reflection, sky reflection, screen-based reflection, and full reflection, respectively. Current mirrored FrameXML feeds those tooltips to CVar values 0–3. Its value 3 display token is `VIDEO_OPTIONS_HIGH`; its tooltip token still ends in `_ULTRA`.
- **VERIFIED (DB2 layouts and 12.1.5.70448 export):** `LiquidType.MaterialID` joins `LiquidMaterial.ID`. Ocean (2), WMO Ocean (14) and Slow Water (5) all use material 1 (LVF 0, Flags 1); their *type* flags are respectively 1039, 1551 and 15. Magma and Slow Slime both use material 2 (LVF 1, Flags 0). The `0x400` type bit correlates with seven named ocean rows in this export; it is not a verified reflection-enable bit.
- **VERIFIED (wowdev layout and offline client evidence):** MH2O stores the liquid type alongside a vertex-format/object selector; both sampled coasts are type 2 with sentinel 42 and depth-only LVF 2. Neither the DB2 schema nor the sentinel makes `LiquidMaterial.Flags` a reflection mask. **VERIFIED for historical 5.0.5.15890 only:** material bit 0 selects the transparent list; the Water and Mercury setup binds separate main/blurred scene and reflection inputs, switches to the mirrored render target for the real-reflection path, and selects nearby reflection planes at detail ≥3 with `reflectionMode` enabled.
- **VERIFIED (DB2 and 12.1.5.70688 native read):** `LiquidObject.Reflection` is a separate field; the definition factory reads it for authored objects, but the shared Ocean/WMO Ocean paths bypass that lookup. In the 70448 export, the set field affects 105 rows (98 Mercury Water, seven Slow Water); it cannot be required for the sampled sentinel-42 ocean. **UNVERIFIED:** exact current Retail bit/override meanings, per-material permutations outside the observed Water/Mercury families, the current Ultra render schedule, and whether a screenshot was taken at Medium or Ultra.
- **VERIFIED (image only):** the linked Retail Bravery reference shows a reflection at the hull. The Westfall ray probes found the authored hull and ocean intersect without any draft or water position change.

## Engine adaptation

- `Water Scene Reflections` is an independent opt-in saved in `graphics.waterSceneReflections`. It adapts the screen-based tier, not every Liquid Detail feature. One counted global write per change avoids material walks, and all newly streamed materials read the same setting.
- The shared terrain/WMO Water path binds eligibility from materials 1 and 3 with the transparent bit set. This includes ordinary exterior water as well as ocean variants; interior WMO, debug fallbacks, and other shader families do not get this new effect. Mercury keeps its existing authored approximation. Forever Material130, including its optional PBR renderer and Type 5 fallback, is not changed.
- The shader traces a short ray against the opaque reverse-Z depth copy already used by refraction. It refines only a crossing, rejects foreground jumps and submerged hits, and fades at the screen and distance limits. A hit blends opaque scene color by Fresnel using a lightly rippled normal; a miss leaves the old color. There is no extra scene render, change to opacity/geometry, or object-specific routing. Transparent or off-screen objects are not in the opaque copy. The exact Retail kernel and its fallback sources are not claimed.

## Sources

- [Blizzard Retail Graphics.lua (FrameXML mirror)](https://github.com/Gethe/wow-ui-source/blob/live/Interface/AddOns/Blizzard_SettingsDefinitions_Shared/Graphics.lua), `GetLiquidDetailOptions`; local CASC export `data/db2/12.1.5.70448/GlobalStrings.csv`.
- wowdev: [ADT/v18, MH2O / Liquid Vertex Format](https://wowdev.wiki/ADT/v18#MH2O_sub-chunk), and WoWDBDefs [LiquidType](https://github.com/wowdev/WoWDBDefs/blob/master/definitions/LiquidType.dbd), [LiquidMaterial](https://github.com/wowdev/WoWDBDefs/blob/master/definitions/LiquidMaterial.dbd), [LiquidObject](https://github.com/wowdev/WoWDBDefs/blob/master/definitions/LiquidObject.dbd). The field layouts do not decode the reflection flags.
- Local 15890 reconstruction `f535c77546ba`, `LiquidSettingsBank.cpp::UpdateRecord`, `LiquidMaterial.cpp::{CMaterialWater,CMaterialMercury}::SetupRender`, `LiquidRenderer.cpp::{RendererDraw,HasRealReflection}`, `WorldScene.cpp::RenderReflection`; current-build read evidence `work/engine-3d/{G4-liquidtype-floats,LIQ-OBJECT-FALLBACK}.md` in the decompilation corpus.
- [Waterline diagnostics](../../../data/diagnostics/survival-boats-2026-11-18/draft-live-5876/waterline-findings.md), including pose and reference provenance.
- [Godot screen reading, opaque-copy boundary](https://docs.godotengine.org/en/stable/tutorials/shaders/screen-reading_shaders.html#behind-the-scenes).

## See Also

- [[northshire-pale-water]] — upstream Water inputs, transmission and the existing Mercury port.
- [[rebuild-guard]] — guard counts for global shader broadcasts.
