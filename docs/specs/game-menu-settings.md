# Game Menu and Settings navigation

Native menus implement Retail `Blizzard_GameMenu/Shared/GameMenuFrame.lua:139-216` and `Blizzard_Settings_Shared/Blizzard_SettingsPanel.xml`. Forever changes art, not controls. [Implementation](../wiki/systems/godot-conversion.md).

## What it must do

- [x] Game Menu preserves Retail order and section spacing for Options, AddOns, Edit Mode, Support, Macros, Log Out, Exit Game, Return to Game.
- [ ] Edit Mode opens the existing HUD editor in a character session. AddOns, Support and Macros open existing settings pages, not invented screens.
- [x] Settings exposes Game/AddOns category sets through shared Retail tabs; search filters category and setting text case-insensitively, groups matching rows by category, and shows an honest empty result.
- [x] Header geometry follows SettingsPanel.xml: GameTab TOPLEFT(32,27), height37; AddOnsTab follows GameTab +5; SearchBox350x22 at Container TOPRIGHT +(4,20). Both skins retain these anchors.

- [x] Footer uses Retail Apply/Close96x22 controls: Close BOTTOMRIGHT(-16,16), Apply RIGHT→Close LEFT-2. Apply is enabled/visible only for unapplied draft setting values; applying commits them without closing Options.
- [x] Defaults retains the existing category-reset action at SettingsList Header TOPRIGHT(-36,-16),96x22, hidden during search; it is not a footer control.
- [ ] Existing immediate setting updates and menu-close behavior remain unchanged; this follow-up does not introduce deferred settings or Retail's discard-confirmation workflow.

- [x] Options sliders use the active skin's `Minimal_SliderBar_*` track, 20×19 thumb, 11×19 back and 9×18 forward art. Standard controls reserve 250 units, inset the track 19 units per side and show the value 25 units after the track. Clicking an arrow changes one step; dragging obeys the same step. The arrow at the current endpoint is disabled. Compact RGB channels use the bare source track and thumb. Retail `Blizzard_Settings_Shared/Blizzard_SettingControls.lua:652–670`, `Blizzard_SharedXML/Shared/Slider/MinimalSlider.xml:3–90` and `.lua:94–142`.

- [x] In every Forever Options category, ordinary control rows use one label/control grid: 37-unit label indent, label end at row center −85, control start at center −80, 26-unit rows and 9-unit gaps. Descriptions appear in [row hover tooltips](options-info-rows.md), not in a text column. Compact two-column controls stay within each cell. Section headings reserve 45 units. Retail `Blizzard_SettingControls.xml:14–22,50–55,107–126`, `Blizzard_SettingControls.lua:329–333,571–576,652–657`, and `Blizzard_SettingsList.lua:43–67`.

- [x] The standalone Game Menu opens Options without an authenticated account. This does not authorize writes to character layouts.

### Display Mode

- [x] Options → Graphics offers **Display Mode** in the Forever skin, with **Fullscreen (Windowed)** first and **Windowed** second. There is no exclusive-fullscreen entry.
- [x] A selection takes effect immediately without the Apply button and persists across a fresh launch. Graphics Defaults returns to Windowed. Profiles without a mode retain their previous startup size and decorations, including the packaged player's maximized start.
- [x] On Windows, Linux Wayland, and Linux X11, Fullscreen (Windowed) covers the monitor without decorations or a display video-mode change. Windowed restores a decorated window.

## How it works

- [Native conversion](../wiki/systems/godot-conversion.md)
- [Display Mode source and native behavior](../wiki/systems/display-mode.md)

## Implementation inventory

- `godot/ui-model/src/ui/screens/game_menu_main.rs`: ordered menu and source sections.
- `godot/ui-model/src/ui/screens/options_menu_{component,header,scroll}.rs`: category sets, header and search row projection.
- `godot/ui-model/src/ui/screens/merchant_frame_component.rs`: shared PanelTab/MinimalTab templates and measured widths.
- `godot/ui-model/src/ui/options_menu_data.rs`: navigation state.
- `godot/rust/src/game_menu.rs`: native actions and search input sampling.
- `godot/core/src/client_options_data.rs`: saved graphics mode.
- `godot/rust/src/display_options.rs`: native window creation and live mode switch.

## Tests asserting this spec

- `godot/ui-model/tests/game_menu.rs`
- `godot/ui-model/tests/options_views.rs`
- `godot/ui-model/tests/options_policy.rs`
- `godot/core/src/client_options_data_tests.rs`: settings without a mode keep it unset; explicit modes survive RON round-trip.
- `godot/tests/display_mode.gd`: authored controls, immediate live transition, persistence, and fresh-process mode.
- `godot/tests/ui_menus_followup.gd`: both-skin native1920x1080 sizes, source-relative anchors and physical clicks.
- `godot/rust/src/ui/scroll_lists_tests.rs`: actual wheel/end-clamp/partial-row geometry, including first/last binding-button visibility.
- `/syncthing/AgentShared/2026-11-18/forever-ui-402a85e6c/`: matched Forever 1920×1080 renders and caption audit for all 14 categories, including scroll endpoints; standalone GameClient slider and Display Mode input and save proof.

## Known gaps (current cycle)

- [ ] Shop: neither StorePublic nor CatalogShop capability exists; Retail hides when both are disabled (`GameMenuFrame.lua:150-157`). No fake shop.
- [ ] What's New: no SplashScreen/CanViewSplashScreen provider. Retail `GameRulesUtil.ShouldShowSplashScreen` returns false without that capability (`GameRulesUtil.lua:70-76`); hidden.
- [ ] Ratings: no ratings frame. Retail shows only when localization enables `ratingsButtonShown` (koKR in `Blizzard_GameMenu/Shared/Localization.lua:9-13`); hidden for this enUS client.
- [ ] Macros page reports planned editor/storage; this change only exposes that existing page. Support remains the existing About/Support page, not Blizzard support services.
- [ ] Search uses supported settings labels and tooltip descriptions, not Blizzard-only initializer search-tag metadata or relevance scoring.

## Out of scope

Exclusive fullscreen, display resolution and monitor selection are not part of Display Mode. Commercial store, splash content, ratings implementation, addon manager and macro execution are not introduced by this follow-up.
