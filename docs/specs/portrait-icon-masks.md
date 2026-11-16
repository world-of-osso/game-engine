# Portrait and icon masks

A texture element declares the Retail `MaskTexture` template that clips it (`mask: IconMask::Circle` in `rsx!`), and the native host composes that mask for any texture that declares one, whatever its frame name. Retail owns masks in templates the same way: `PortraitFrameBaseTemplate`'s `CircleMask` (`Blizzard_SharedXML/Mainline/SharedUIPanelTemplates.xml:564-574`) and `CircularItemButtonTemplate` (`Blizzard_ItemButton/Mainline/ItemButtonTemplate.xml:5-21`). How it works: [icon masks](../wiki/systems/icon-masks.md).

References are under `~/.cache/wow-ui-sim/blizzard-ui/retail/AddOns/`.

## What it must do

### Declaration
- [x] `TextureData::mask` names the declared template; the `mask` attribute sets it, and a reused frame keeps it only while its definition still declares one (ui-toolkit `texture_mask_attribute_names_the_mask_template`, `reused_texture_keeps_a_mask_only_while_its_definition_declares_one`).
- [x] `IconMask` lists the templates, each citing its Retail source; its attribute value round-trips (`every_mask_round_trips_through_its_attribute_value`).
- [x] No frame-name allow-list: a portrait-named texture without a declaration stays unmasked, and any texture that declares a mask is composed (`masks_follow_the_declaration_not_the_frame_name`).
- [x] An unknown mask name draws no icon rather than the square art (`unknown_mask_draws_no_icon`).

### Templates that declare masks
- [x] Window portraits (`window_portrait_texture`, `window_portrait_atlas`, the backpack and spellbook portraits) declare `Circle`: `SetPortraitToAsset` / `SetPortraitAtlasRaw` draw into the `CircleMask`ed `PortraitContainer.portrait` (`Blizzard_SharedXML/PortraitFrame.lua:47-65`). This covers Professions (`Blizzard_ProfessionsFrame.lua:242`), Mail, Flight map, Collections, Adventure Guide, Cooldown settings, Petition, the merchant buyback icon (`MerchantFrame.lua:508`), Transmog (`Blizzard_Transmog.lua:113`), the Housing dashboard (`Blizzard_HousingDashboard.lua:4`) and Group Finder (`PVEFrame.lua:361`, `Blizzard_ChallengesUI.lua:136`).
- [x] Bag bar icons declare `Circle` (`CircularItemButtonTemplate`); character-create race/class/form icons declare `Circle` (`RingedMaskedButtonTemplate`, `RingedFrameTemplate.xml:51`).
- [x] The Professions output icon and the Auction House item display declare `CircularGiantItem` (`ProfessionsOutputButtonTemplate`, `Blizzard_ProfessionsTemplates.xml:285`; `ItemButtonTemplate.xml:23-41`).
- [x] Talent, Profession specialization, Journeys, Trading Post, Group Finder category, Forever side-tab and Forever chat-glyph icons declare their template masks (see `godot/ui-model/src/icon_mask.rs` for each source line).
- [x] Forever `ColoredProgressBarTemplate` fills (reputation and skill bars) declare `ForeverStatBar`: the bar's `common-stat-bar-Mask`, three-sliced across the bar at atlas height, clips the fill so its shown pixels stay inside the drawn border's rounded ends; a 0% fill draws nothing (Camelot `ColoredProgressBar.xml:15-32`; `forever_bar_fill_is_clipped_by_the_bar_mask`, `forever_reputation_bars_fit_rows_borders_and_frame_at_both_resolutions`).
- [x] Retail's pre-rounded portrait art without a mask stays unmasked: `FriendsFrameIcon` (`FriendsFrame.xml:482`), the Communities tabard (`CommunitiesFrame.xml:328-353`).

### Composition
- [x] Every canvas runs the mask pass after its postsetup, whatever its `ScreenPostsetup`; the Professions portrait is composed round in both skins (`professions_portrait_is_composed_round_in_both_skins`).
- [x] Atlas-sourced portraits are composed from the active skin's atlas region.
- [x] Guard over 23 panel canvases in Modern and Forever: a portrait-named texture inside a portrait ring declares a mask; every declared mask is composed and a round one has transparent corners; no portrait-sized texture draws past the ring at the corners of the portrait well, and a masked portrait stays inside the well's circle (`every_panel_portrait_and_round_icon_is_masked_in_both_skins`). Each ring's well is its own: the `PortraitFrameTemplate` corner rings the 58px `CircleMask`, `HeldBagLayout`'s small corner the 36px bag portrait. Seeded faults fail it: the `CircleMask` dropped from `window_portrait_texture` (nine panels, both skins), and the old 62px PlayerSpells portrait (rim, both skins).
- [x] The PlayerSpells portrait draws at the `CircleMask` rect of the shared slot, not the 62px portrait rect, so no icon shows past the ring (`Blizzard_PlayerSpellsFrame.lua:336-337`).
- [x] Container frames use `HeldBagLayout`'s small corner in both skins (`ContainerFrame.xml:220`, `NineSliceLayouts.lua:364`); its ring matches the 36px bag portrait in both skins' art (`held_bag_ring_matches_the_masked_portrait_circle_in_both_skins`).

## How it works

- [Icon masks](../wiki/systems/icon-masks.md)

## Implementation inventory

- `../ui-toolkit/core/src/widgets/texture.rs`: `TextureData::mask`.
- `../ui-toolkit/core/src/attrs.rs`, `widget_def_diff.rs`: the `mask` attribute and its reset on re-apply.
- `godot/ui-model/src/icon_mask.rs`: `IconMask` templates and `masked()` for shared art helpers.
- `godot/ui-model/src/ui/screens/quest_art.rs`: `window_portrait_texture`, `window_portrait_atlas`.
- `godot/rust/src/ui/icon_masks.rs`: the host composition pass.
- `godot/rust/src/ui/mod.rs`: `RegistryModel::apply_postsetup` runs the pass for every canvas.

## Tests asserting this spec

- `godot/rust/src/ui/portrait_mask_guard_tests.rs`
- `godot/rust/src/ui/icon_masks.rs` (tests module)
- `godot/ui-model/src/icon_mask.rs` (tests module)
- ui-toolkit `core/src/attrs_layout_tests.rs`, `core/src/widget_def_diff.rs`

## Known gaps (current cycle)

- [ ] Window portraits draw the art scaled into the 58×58 mask rect rather than at 62×62 under a 58×58 mask (existing `window_portrait_slot` geometry).
- [ ] The survival thirst drop icon is a `texture_file` and is not masked (the pass composes FileDataID and atlas art only).

## Out of scope

- Native unit-portrait hosts (`PortraitSlot::mask_fdid`) already carry their mask on the slot and are drawn by `unit_portraits.rs`.
