# Icon masks

Spec: [portrait and icon masks](../../specs/portrait-icon-masks.md).

## How it works

- A texture element declares its Retail `MaskTexture` template in `rsx!`: `mask: IconMask::Circle`. Shared art helpers that return one texture element (`bank_art::texture`, `cropped`) get the declaration through `icon_mask::masked(element, mask)`. The declaration lands in ui-toolkit `TextureData::mask`; a reused frame clears it whenever its definition is re-applied, so a mask never outlives the element that declared it.
- `IconMask` (ui-model `icon_mask.rs`) names each template and cites its Retail source: `Circle` (`TempPortraitAlphaMask`, FDID 130924), `CircularGiantItem` (46px icon, 42px mask inset 2), `GroupFinderButton` (66/62), the talent masks, the Journeys masks, the Trading Post masks, Forever `SideTab` and `ForeverGlyph`.
- The host pass (`godot/rust/src/ui/icon_masks.rs`, `IconMasks::apply`) runs at the end of `RegistryModel::apply_postsetup` for every canvas. It reads each texture's declared mask and art (a FileDataID with its `tex_coords`, or an atlas member's region under the active skin narrowed by `tex_coords`), alpha-composites the template mask, and swaps the source for a cached dynamic texture. A failed composition draws nothing; there is no fallback to square art. FDID 0 is an empty portrait.
- Retail's own pre-rounded art (`FriendsFrameIcon`, the Communities tabard) declares nothing and is not masked, as in Retail.

## Why not frame names

Until 2026-11-15 the pass used a hand-kept allow-list of frame names (`is_round_icon`, `mask_of`) and ran only from some `ScreenPostsetup` arms. A new panel, a renamed frame or a canvas without that postsetup stayed square. The user's Professions report: `ProfessionsPortrait` was on the list, but the Professions canvas uses `ScreenPostsetup::None`, so the pass never ran there. Collections, Petition, Transmog, Housing, Group Finder and the merchant buyback portraits were never on the list. The mask now belongs to the template, as Retail's `PortraitFrameBaseTemplate` `CircleMask` does (SharedUIPanelTemplates.xml:564-574).

## Guard

`portrait_mask_guard_tests.rs` builds 23 panel canvases through the production model sync in Modern and Forever. It checks that portrait-named textures inside a portrait ring declare a mask, that every declared mask is composed, and that round masks have transparent corners. It also samples the composed pixels at the corners of each portrait well, outside the circle, for every portrait-sized texture there. That catches square icons and square backdrops by their pixels, so pre-rounded Retail art passes.
