# Shared Retail menu and navigation primitives

Dropdowns, context menus and breadcrumb navigation implement Retail Mainline `Blizzard_Menu` and `Blizzard_FrameXML/Mainline/NavigationBar.xml`. Forever changes art through existing atlas resolution, not elements, layout or behavior. [Implementation](../wiki/systems/menu-primitives.md).

## What it must do

- [x] Shared WowStyle1 dropdown uses the XML text-holder, 27px arrow and horizontal Text anchors while preserving callback names and caller dimensions. The rendered caption line must center on the source Text region (`TOPLEFT 8,-8`, height10, default `justifyV=MIDDLE`), even when the native Label needs a taller box. AH retains its Number12Font/RIGHT caller override. Filter remains a 20px Text region anchored TOP; WowStyle2 remains a centered 20px Text region. All dropdown captions retain the templates' `wordwrap=false`: long selected captions remain one line with the existing single-line truncation rather than wrapping.
- [x] Filter and WowStyle2 variants expose open/disabled state and the 23px reset control; Filter follows measured-text+60 source resizing.
- [x] Context menus use MenuStyle1 backdrop/insets and sourced button, checkbox, radio, title, divider and submenu elements; disabled entries lose responders and selection-art saturation. An empty title omits title/divider rows. Uniform radio root descriptions, including the follower dungeon type selector, retain their selected radio marker rather than using a push-button row.
- [x] Dropdown menu rows show the full 128×16 `UI-QuestTitleHighlight` texture stretched to the row on pointer hover, additive and behind its label and radio. The shared `MenuVariants.CreateHighlight` uses the same file and full UVs in Retail and Forever; `MenuTemplates.ButtonInitializer` handles hover separately from draw order.
- [x] Menu proxies use `FULLSCREEN_DIALOG`, matching Mainline `Menu.lua:2080–2094` and `UIDropDownMenu.xml:3`. Shared backdrop, row and label order stays above dialog owners regardless of their frame levels; pointer selection remains unchanged. Godot projects distinct `(strata, level, raise, draw-layer)` layers densely below the existing highlight plane; excess distinct layers fail explicitly and report once, never clamp. Frames sharing a layer do not consume extra z capacity.
- [x] A visible `FULLSCREEN_DIALOG` popup host draws above lower-strata action-bar and compact party-frame hosts in separate `RegistryUi` CanvasLayers. Hidden popup frames do not promote a host, and `Tooltip` remains above menus.
- [x] Dungeon/raid difficulty companion submenus retain their existing higher frame level and use the shared parent's `FULLSCREEN_DIALOG` stratum. Only ordering changes; rectangles, entries, enabled state and actions remain unchanged.
- [x] RaidTarget submenu icons use Retail's 16px right-edge placement, with labels ending at the icon slot's left edge; icon textures, ticks and highlights inherit popup strata, and the None row reserves the same blank icon slot.
- [x] Shared NavBar exposes home, measured breadcrumbs and overflow; world map consumes it.
- [x] Both skins retain identical geometry/actions; native captures match source XML.

## How it works

- [Shared primitives](../wiki/systems/menu-primitives.md)
- [Cross-host RegistryUi order](../wiki/investigations/registry-ui-host-layer-order.md) — cause, layer mapping and focused proof.

## Implementation inventory

- `godot/ui-model/src/ui/screens/menu_primitives.rs` — dropdowns and context menus.
- `godot/ui-model/src/ui/screens/inworld_unit_frames_component.rs` — supplies RaidTarget marker textures for submenu rows.
- `godot/rust/src/unit_menu.rs` — supplies target-marker indices, including the blank None slot.
- `godot/rust/src/ui/canvas_layer_order.rs` — maps visible popup strata to host CanvasLayer bands.
- `godot/rust/src/ui/mod.rs`, `godot/rust/src/window_stack.rs` — recalculate layers after model sync and host restacking.
- `godot/ui-model/src/navigation_bar.rs` — shared breadcrumb navigation.
- `godot/ui-model/src/ui/screens/world_map_frame_component/chrome.rs` — world-map consumer.

## Tests asserting this spec

- `godot/ui-model/tests/menu_primitives.rs` — source art and caption-center geometry, responders, disabled selection art, measured resizing, menu-row strata and RaidTarget icon geometry, and press/overflow state.
- `godot/rust/src/unit_menu.rs` — target-marker entry order, icon indices and actions.
- `godot/tests/dropdown_caption_centering.gd` — Forever native rendered caption alignment across WowStyle1, Filter, WowStyle2, AH font overrides, Group Finder and six Options dropdown captions; it also saves a Quest Log control capture (Quest Log has no shared dropdown callsite).
- `godot/tests/menu_primitives_capture.gd` — both-skin native backdrop opacity and source-pixel slice-edge regression; inspected PNGs under `/syncthing/AgentShared/2026-10-13/ui-primitives/`.
- `godot/tests/guild_menu_order.gd` — actual projected rank-menu order above Last Online/public/officer notes and GuildControl navigation control, both skins.
- `godot/tests/projection_order.gd` — actual native tooltip/dialog, conflicting-strata/level, raise and sibling-ID render/pointer controls, including reused sibling reordering.
- `godot/tests/unit_menu_order.gd` — dungeon and raid companion submenu-over-parent native order in both skins.
- `ui/projection_order.rs` tests — dense ordering, repeated-frame capacity and explicit distinct-layer exhaustion.
- `godot/rust/src/ui/canvas_layer_order.rs` tests — cross-host popup order above action-bar and compact party-frame layers, hidden-menu behavior, tooltip precedence and band boundaries.

## Known gaps (current cycle)

None open for the current cycle. The full GameClient Group Finder Type evidence is recorded in the [menu-primitives wiki](../wiki/systems/menu-primitives.md#wowstyle1-caption-source-region-alignment-2026-11-11).

Source textures used by these templates are present in canonical `data/textures/`; no extraction performed.

## Out of scope

- CASC extraction while install-following work is blocked; no fabricated art substitutions.
- Rebuilding unrelated screen layouts.
