# Forever InsetFrameTemplate Border Layering

VERIFIED, SYMPTOM: The Forever CharacterFrame lacked the stats-pane inset border. The first implementation added the shared art, but a 1920×1080 Linux headless capture still showed its right edge masked by class artwork.

## Content

### Root cause

VERIFIED, SOURCE: `ui_toolkit::art_layout::border_art` emits inset edges on `BORDER`; the UI draw-layer order places `ARTWORK` above `BORDER`. CharacterFrame's sibling stats backgrounds use `ARTWORK`, so they covered the inset edge pixels.

VERIFIED, GEOMETRY: The shared NineSlice source places its 3px bottom edge at `y + height - 2`, which extends one pixel below the pane bounds. The pixel fixture allows this source-defined overhang; it does not change the pane geometry.

VERIFIED, TEST DEFECT: The first pixel test measured contrast against the textured pane, so it reported 100% edge coverage even when the right border was hidden. Pixel toggling showed 0/1,359 changed right-edge pixels and 196/663 bottom-edge pixels.

### Fix

VERIFIED, CODE: The shared `inset_border` helper promotes its parts to `OVERLAY` for Forever screens. Modern keeps the original `BORDER` layer. CharacterFrame emits this inset only in Forever, so its Modern registry tree remains unchanged.

VERIFIED, SCOPE: Other Forever panels that use the same helper receive the layer correction. The full UI-model integration target and the Forever CooldownSettings art fixture both pass.

### Proof

VERIFIED, PIXELS: The Linux headless Forever fixture toggles the rendered right and bottom edge nodes and compares the resulting pixels. The final output changes 204/1,359 right-edge pixels and 196/663 bottom-edge pixels at a max RGB delta threshold of 0.005.

VERIFIED, MODERN: `game-engine-ui-model --test integration` passes 747 tests, including the Modern CharacterFrame tree and small-window snapshots; 6 tests are ignored.

VERIFIED, REFERENCE: Local Retail build `12.1.5.70448` and Forever build `1.60.1.69913` map the same `InsetFrameTemplate` atlas members to BLP sheets 1723831, 1723832 and 1723833. The source-art crop and before/after 3× nearest-neighbour images are in `/syncthing/AgentShared/2026-11-13/character-frame/`.

VERIFIED, SCOPE: The inset-layer correction did not change the outer metal frame. Its earlier empty-preview bottom-band comparison changed 0/3,876 pixels; that was not populated live verification.

VERIFIED, OUTER FRAME: A separate populated 1920×1080 Forever capture shows the outer right and bottom metal edges. The current-master proof, deployed fix commit, and screenshot build limitation are recorded in [[forever-character-frame-outer-border]].

## Sources

- [`art_layout.rs`](../../../../ui-toolkit/core/src/art_layout.rs) — inset NineSlice geometry and source draw layer.
- [`strata.rs`](../../../../ui-toolkit/core/src/strata.rs) — UI draw-layer ordering.
- [`auction_house_frame_art.rs`](../../../godot/ui-model/src/ui/screens/auction_house_frame_art.rs) — shared inset layer mapping.
- [`character_frame/art.rs`](../../../godot/ui-model/src/character_frame/art.rs) — Forever-only CharacterFrame inset.
- [`character_frame_inset_border.gd`](../../../godot/tests/character_frame_inset_border.gd) — render-on/render-off pixel test.
- [`cooldown_settings_art_fidelity.gd`](../../../godot/tests/cooldown_settings_art_fidelity.gd) — shared-helper consumer capture.
- [Character Frame spec](../../specs/character-frame.md) — panel contract.

## See Also

- [[ui-system]] — shared registry draw layers and art helpers.
- [[forever-character-frame-outer-border]] — populated live proof for the separate PortraitFrame NineSlice edges.
