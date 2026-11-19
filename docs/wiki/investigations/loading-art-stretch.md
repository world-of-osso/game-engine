# Loading art stretch

The November 19, 2026 Windows report names engine `c103f462c`. The saved-token and world-loading backgrounds had different sources and different distortion bugs. The source textures did not lose resolution during player packing.

## Before

VERIFIED from `149ce85b2`/`c103f462c` source and before frames on private UDP 5975:

| Visible step | Source in the reported code | Native draw |
| --- | --- | --- |
| Manual Login (not visible on successful saved-token launch) | `data/glues/common/world-of-osso-background.ktx2`, 1536×1024 | Stretched to the window |
| Connecting, then Retrieving character list | Adventurer's Rest `TextureKit=5671` → `CampCollection-BG-image1`; 214×173 atlas member, FDID 6375814 (1024×1024 sheet) | 214×173 expanded to the full window; different X/Y scale. The unused `-2x` member is only 428×346 on FDID 6375817 (2048×2048 sheet). |
| Character select | Live authored Warband campsite and roster model | 3D camera viewport. Saved-token startup skips the separate character preparation loading screen; ordinary login uses it until the campsite is ready. |
| Ordinary preparation and Enter World | `data/ui/loading-screen-cathedral-bg-v1.png`, 1536×1024 | Forced to 2160×1080 on both test viewports. It cropped 120 px per side at 1920×1080 and left 200 px per side at 2560×1080, but distorted the pixels in both cases. |

The native UI decoder read mip 0 and uploaded RGBA8 at the decoded dimensions, without GPU mipmaps. The old TextureRect used scale-to-rect and inherited viewport filtering. Neither a smaller shipped file nor a wrong mip was the cause. `6375814` is the correct FDID for a *collection card*, not a fullscreen texture.

## Retail comparison and fix

VERIFIED: Gethe's mirror has `AccountLogin.xml` draw `LoginBackgroundModel` (`ModelFFX`) and `AccountLogin.lua` register it via `SetLoginScreenModel`. `GlueParent.lua::GlueParent_UpdateDialogs` overlays the connection state on current Glue; `CharacterSelect.lua` manages the retrieval overlay and uses the live Warband scene. No GlueXML fullscreen camp-card path was found in these sources. Osso retains its existing login art, not Retail's 3D login model. Manual Login and saved-token glue now use the same backdrop composition and center-crop the full KTX2 at a uniform scale. Connecting and Retrieving keep this backdrop until the roster replaces them; neither renders the login form.

VERIFIED: image selection in Retail 70688 `LoadingScreen.cpp` is native, not a Lua loading-screen template. The selector at `0x140205bcf` compares display aspect against `1.334333…` and `1.601` and selects an authored legacy variant. `LoadingScreens` also provides a main image for modern rows. Map identity joins `Map.LoadingScreenID` and ordered `MapLoadingScreen` bounds to `LoadingScreens.ID`. The shipped active export gives world map 0/Stormwind row 4, wide FDID 1498773 (2048×1024, embedded logo); a matching northern region on that map gives row 664/FDID 8195041 (2992×1684). Stockade exemplifies narrow-only row 194/FDID 131870 (512×512). No resolution upgrade can be inferred for maps with low-resolution originals.

Native projection now uses a single scale for the decoded crop: `max(window / texture)` for the glue crop, `min(window / texture)` for centered world art, with a black backing layer. These use linear sampling of the uploaded top level, not a downscaled pack or another mip. The position and size of login fields, notices and progress overlays do not depend on the art rectangle. World art does not affect loading readiness. Modern loading-screen skin layers, separate logo compositions and taxi-specific loading sequences are outside this fix. The active Retail `LoadingScreens` export has no rows for some Forever-exclusive map references; those unresolved references are reported, not replaced with another map's art.

## Bundle

`target/deploy/player.generated` is a sparse staging directory, not the full assembled shared player. The pack index identifies both the Windows DLL and runtime, even when those native sources are not in that directory. The existing index contains 6375814, staged 6375817, the login KTX2 and the cathedral PNG; it does not contain the two new example destination IDs. The updated assembler stages the full original BLP bytes from local CASC and maps the same data paths for both platforms. The proof ledger distinguishes the existing Windows-bearing index from non-published regenerated texture packs.

## Sources

- `Blizzard_GlueXML/Mainline/{AccountLogin.xml,AccountLogin.lua,CharacterSelect.lua}` and `Blizzard_GlueParent/Mainline/GlueParent.lua`, Gethe/wow-ui-source; local extracted Glue and `/home/osso/Projects/wow-retail-decompile/Wow70688.decrypted.exe`.
- Pinned `data/db2/active/{Map,MapLoadingScreen,LoadingScreens,UiTextureAtlas,UiTextureAtlasMember,UiTextureKit}.csv`, `data/WarbandScene.csv`, and local CASC.
- Before/after frames, native fit measurements and asset receipts: `/syncthing/AgentShared/2026-11-19/loading-stretch/`. The prior `connecting-3x.png` from November 18 crops only the dialog; it is not a background-size measurement.

## See Also

- [Character-select loading](../../specs/character-select-loading.md)
- [World loading](../../specs/world-loading.md)
- [Player bundle staging](../../specs/player-bundle.md)
