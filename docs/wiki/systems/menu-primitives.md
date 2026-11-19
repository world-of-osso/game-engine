# Shared Retail menu primitives

Shared dropdown/menu art lives in `godot/ui-model/src/ui/screens/menu_primitives.rs`; breadcrumb navigation lives in `navigation_bar.rs`. [Contract](../../specs/menu-primitives.md).

## API and rendering

`dropdown_button` keeps the existing `DropdownButton` fields and y-up offset. `dropdown_button_with_state` adds style, open/enabled state and optional reset responder without changing old callers. Styles map to Mainline WowStyle1, Filter and WowStyle2. Filter follows source resizeToText: measured label width+60; non-Filter styles preserve explicit dimensions. Filter/Style2 text displaces +2,+1 while pressed. All dynamic menu state remains reducer-owned. `menu_element` exposes button/checkbox/radio/title/divider/submenu art with enabled and selected state; rectangle coordinates are y-down. `context_menu` keeps its existing title/plain-item API. `context_menu_with_rows` composes existing source radio/checkbox elements; `menu_row_rect_with_heading` shares the same8px inset/20px pitch with headerless roots. An empty title omits CreateTitle/CreateDivider and their33px allocation, as required by the follower type menu in LFDFrame.lua; titled Options/menu consumers retain their layout. [Native follower proof](follower-dungeons.md#retail-template-layout-repair--2026-10-13).

Atlas names resolve under active skin; source file regions remain source files in both skins. NavBar counts full widths from the end with a 20px buffer. The previous crumb draws its seam over the next body; only home/overflow use a positional overlap (15/18px). A caller with a sibling list requests the independent 27×31 arrow and measured caption +53px width. `WorldMapDisplay` owns the open popup. For known-eligible `UiMap` rows with art, sibling items are sorted by name; unknown player-conditional maps and multifloor groups are not modeled. Eligibility for unconditioned maps is inferred from Retail 70688/Forever 70707. Both local FrameXMLs (Retail 70783, Forever 70707) bind `CS_HelpTextures`/`CS_HelpTextures_Tile` as files. The active Forever 70938 set-1 atlas export contains no replacement member.

RegistryUi synchronizes child normal/pressed regions and dropdown atlas states after screen sync and pointer input. `menu_template_art` sets authored ADD/tile flags unavailable as RSX attributes and applies Retail `C_Texture.GetAtlasInfo` slices: backdrop16/13/16/19, text holder16/0/19/0, Filter8/0/18/0, Style2 12/0/12/0. Whole-member stretching shifts the backdrop metal edge into labels; the native fixture checks source edge pixels. The real world-map consumer and standalone shared-menu capture use the same code paths.

## Native menu order (2026-10-18)

Direct member-rank native capture exposed menu rows behind the card's Last Online and notes. The shared menu used Dialog/level60, while the detail card used level1000; Godot painted `strata*100 + level + draw-layer`, allowing a lower stratum's high level to overtake menus and even tooltips. Native regression records actual menu z563 below Last Online1503; functional clicks alone missed this because pointer selection already sorts strata before level.

Shared menu builders now use Mainline `Menu.lua:2080–2094` / `UIDropDownMenu.xml:3` FULLSCREEN_DIALOG. Projection ranks distinct `(strata, frame-level, raise-order, draw-layer)` layers in registry order at z0–3999, reserving the existing absolute highlight plane4000. Repeated frames share a rank; more than4000 distinct layers returns an explicit error through the existing once-only error reporter, without clamping or changing hit testing, ownership or layout. Native ranking leaves registry fields unchanged; ranks are transient. Shared-menu source strata changes update only five context-menu and16 dungeon-companion stratum fields in the unit-frame golden; every geometry/content/art byte remains unchanged. Reused native siblings sort by ID to preserve the pointer tiebreak rather than adopting authored child reordering. Trading Post retains its existing source owner+500+menu-depth override. Tooltip-owner menu promotion is not added: no current shared-menu caller owns a tooltip frame.

The 18 consumer files/24 calls cover guild detail/control/roster/news, group/unit frames, adventure guide/journeys, follower selection, PvP bonus, Options, housing settings/storage, pet/mount/toy journals, Trading Post and AH duration. Trading Post overrides order; AH overrides fonts only. The unit-frame dungeon/raid companion retains its existing level61 over the shared level60 parent and now uses the same FULLSCREEN_DIALOG stratum. No companion geometry, entries or behavior changes. Native effective-order regressions pass: guild menu over Last Online/public/officer notes plus GuildControl navigation in both skins; tooltip over high-level dialog, strata precedence, raise order and ID ties including reused sibling reordering; dungeon/raid companions over their parent in both skins. The layer allocator also covers10000 distinct frame IDs sharing one layer and explicit capacity exhaustion without clamping. Pointer comparison code remains untouched.

The non-mutating census runs during existing golden assertions:50 actual registry/root observations, maximum16 distinct layers in the193-frame GameMenuRoot scene, versus4000 available native layers. Portrait-party uses4 layers; chat/meter/tooltip hash scenes use4/3/2. Combined `modern_` checks pass Godot13, UI-model library1 and integration33; two ignored cases are fixture regeneration, not acceptance failures. All golden geometry, content, art and hashes stay unchanged; only the21 declared context/difficulty stratum fields above change. Census output does not alter serialized fixture output. Lead gatemo592 landed the shared fix. Refreshed real-world guild captures then assert backdrop z18 above Last Online15/public16/officer16 in both skins; individually inspected menu PNGs show the source backdrop/radios above the covered card content. [Frozen artifact, real assignment/reopen and published-original acceptance](guilds.md#native-acceptance-2026-10-18) records the bounded rendered proof; it does not claim a rendered census of all18 callers or an engine exit-cleanup fix.

## WowStyle1 caption source-region alignment (2026-11-11)

VERIFIED: Forever `Blizzard_Menu/Mainline/MenuTemplates.xml:20–25` anchors WowStyle1 Text at TOPLEFT `(8,-8)`, gives it height10, and omits `justifyV`; `Blizzard_SharedXML/UI.xsd:768` sets the default to MIDDLE. VERIFIED: The source Text-region center is y13 relative to the 25px dropdown owner.

VERIFIED: Commit `65168d644` keeps a full-height native Label and sets its top to `8 + 10/2 - owner_height/2`, so its center matches the source Text-region center. VERIFIED: The source left and Arrow-relative right edges remain unchanged.

INFERRED: The earlier full-owner rectangle centered at y12.5 on a 25px owner, 0.5px above the source-region center y13; it corrected the prior native font-minimum displacement but did not reproduce the exact Retail reference region.

VERIFIED: `FontStringData::default()` already sets `justify_v=MIDDLE`; commit `ea6d3e4ff` removes a redundant RSX override, while the UI-model test still asserts MIDDLE. VERIFIED: No toolkit edit is needed for vertical justification.

VERIFIED: Commit `5a0fc9369` preserves explicit `wordwrap=false` and one-line projection; this handles overflow, not vertical placement. VERIFIED: Commit `b0b891962` changes six Modern WowStyle2 golden rows from `max_lines=None` to `Some(1)` without changing their offsets; retain that separate one-line contract. VERIFIED: Commits `1b7e94934` and `af76f566d` added rectangle-center and one-line tests, not rendered source-region alignment; `016028982` changed AH spec text only.

VERIFIED: AH `duration_top` retains its `+2` owner offset because Forever AH XML anchors the control at y=-2; it is not a caption correction. VERIFIED: Current Quest Log source has no shared dropdown helper callsite, so its requested screenshot is a control view, not evidence for this component.

VERIFIED: The final rendered-caption harness passes 7/7 preview views and 12 caption checks at 1920×1080. The targeted UI-model integration filter passes 7/7 (721 filtered), `cargo fmt --check` passes, and the helper-driven debug/release extension builds completed with zero Rust warning/error lines. Style1 line centers are exact; the seven Style2 lines differ from source by only ±0.5px because of integer Taffy rounding. These captures are RegistryUi/UiAuditProbe previews, not full GameClient proof.

### Full GameClient capture (2026-11-12)

VERIFIED: On November 12, 2026 local time, the pinned full GameClient opened Group Finder with the landed default `I` keybind (`9eef093da`) while the disposable character kept the default Forever layout. The UI tree records one visible `LFDQueueFrameTypeDropdown` at `(455,200,200,25)` and its visible `Follower Dungeons` FontString region at `(463,201,166,24)`, whose center is y=13 relative to the dropdown owner. This matches the source Text-region center. The inspected 1280×720 screenshot is `data/diagnostics/dropdown-valign-2026-11-11/live-client-group-finder/full-gameclient-group-finder-type.webp`; its UI tree is `client-ui-tree-i.txt`, and the inspected nearest-neighbour comparison with the user's Retail crop is `visual-review/full-gameclient-vs-retail-type-dropdown-2x.png`. This proves one live control's caption placement, not whole-screen pixel parity.

### Historical native proof (2026-10-15)

VERIFIED (historical): The first native implementation used the XML 10px Text height, while the 12px packaged fonts required a 15px Label minimum and the projection avoided clipping. VERIFIED (historical): Its paired captures measured the caption 3px below the owner center.

VERIFIED (historical): Commit `5421b1f0c` changed the WowStyle1 Label rectangle to full owner height. VERIFIED (historical): The old proof measured a zero rectangle-center delta after that change, kept long captions to one line, and found unchanged Filter/WowStyle2 controls; it did not assert the rendered line center against the Retail Text region. VERIFIED (historical): The capture ledger is `data/diagnostics/ui-questlog-dropdown-centering-2026-10-15/caption-centering-proof-ledger.json`.

VERIFIED: Toolkit core's explicit `word_wrap` and `max_lines` attribute contract is documented in [FontString layout](../../../../ui-toolkit/docs/specs/font-string-layout.md); these flags remain separate from the vertical-position correction.

## WowStyle2 Forever atlas state audit (2026-11-11)

VERIFIED: Forever `Blizzard_Menu/MenuTemplates.xml:4,18–35` assigns `common-dropdown-c-button` to Background. `Blizzard_Menu/MenuTemplates.lua:1077–1092` selects that idle atlas only when enabled, not hovered/down, and the menu is closed; hover, pressed, pressed-hover, open and disabled states use their separate source atlas names.

VERIFIED: Forever `UiTextureAtlasElement.csv` maps ElementID25502 to `common-dropdown-c-button`. Its set-1 idle member38760 uses atlas3976 / FDID8069112 at `(144,85,39,39)`; hover-1 member38762 uses `(257,29,39,39)`; open member38765 uses `(298,29,39,39)`. The Forever resolver prefers set1 and groups members by ElementID name, so the `-c60` committed member names resolve under the canonical atlas names.

VERIFIED: The RegistryUi Style2 preview passes `open=false`, `enabled=true`, and its drawn border matches the set-1 idle crop exactly across both 12px side slices (mean RGB error0). The brighter hover-1 and open crops are distinct. The earlier gray comparison used Modern/set0 FDID5390329 and is not a valid Forever reference. No shared-component art change or defect test is needed. The pointer-state probe images are identical; they do not establish live-client hover behavior.

## Source-decimal gotcha

The current RSX parser truncates bare float literals to their integer prefix. Native capture found `selection_list::menu_background` alpha0 instead of source.925, making authentic menu borders invisible. Express fractional attrs as strings/dynamic expressions: `alpha: "0.925"`, reset `button_highlight_alpha: "0.4"`. The native capture fixture checks actual CanvasItem opacity, not source spelling.

## Proof

Targeted integration module `tests/menu_primitives.rs` asserts source geometry, active-skin art, callbacks, selection ticks, disabled items, reset control, overflow retention and pressed art. `godot/tests/menu_primitives_capture.gd` mounts actual RegistryUi in each skin, waits for async art and saves PNGs; native backdrop RED is retained under `data/diagnostics/ui-primitives-2026-10-13/`.

## Shared UIPanel button art — 2026-10-14 assignment

`quest_art::panel_button` now emits the actual UIPanel sheet files through toolkit RSX `button_fdid_up/pressed/highlight/disabled`, reusing the existing `ButtonData` texture slots. FDIDs130828/130825/130826/130824 are Up/Down/Highlight/Disabled. `ui::parts::project_panel_button` crops the80×22 member from the128×32 sheet, keeping12px caps even when a caller changes height; highlight is additive. Generic default-button rendering and other template families are unchanged. Five caller-specific repairs (Settings, Talents, customer orders, guild ranks and tabard registration) became redundant and were removed. [Contract](../../specs/gameplay-panel-fidelity.md#shared-uipanel-buttons).

Proof: toolkit attribute/action rebuild RED→GREEN1, real-screen/postsetup-family UI40, native projection24 and emitted Quest/Mail golden controls3 pass; engine/toolkit checks and format pass. Quest Accept, Mail Cancel, disabled Raid Info Extend and Bank Deposit retain their authored/Lua-sized rectangles in both skins. All ten full-HD after views and four-window before/after pixel comparisons were inspected. Settings is an additional control. Captures: `AgentShared/2026-10-14/ui-questlog-helpers/{shared-helper-before-scale1,shared-helper-panel-after}/`; exact source/binary/image hashes and commands live in `data/diagnostics/ui-questlog-helper-fidelity-2026-10-14/helper-proof-ledger.json`.

Before views use the archived7cb2dfee2 renderer in the current native host with the corrected scale1 fixture, not a complete historical client. Initial Quest/Mail captures inherited scale1.40625 and are diagnostic only; their replacements assert exact source geometry. Supplied offline samples prove presentation, not server authority or every helper caller. Window-background tiling has its own implementation and proof boundary below.

Sources: `Blizzard_SharedXML/SecureUIPanelTemplates.xml:39–78`, `.lua:40–80`; Mainline `SharedUIPanelTemplates.xml:3–5,315–320`. Both skins use the same source file button geometry; existing surrounding skin art remains unchanged.

## Shared window texture tiling — 2026-10-14 assignment

`quest_art::window_background` emits one rock region at `(2,21)` with dimensions `(width−4,height−23)`, repeating both axes. The former split at Y51 restarted the texture origin. `_UI-Frame-TopTileStreaks` starts at `(6,21)`, has height43 and width `width−8`, and repeats horizontally only. Retail `Blizzard_SharedXML/Mainline/SharedUIPanelTemplates.xml:76–78,598–609,663–675` supplies these bounds and flags. Border and portrait geometry are unchanged.

Toolkit RSX `horiz_tile`/`vert_tile` write the existing `TextureData` flags independently; native projection already supports repeating a cropped atlas member rather than its entire sheet. Toolkit and engine consumers must land together. [Contract](../../specs/gameplay-panel-fidelity.md).

Proof: toolkit axis/rebuild RED→GREEN1; real Quest/Mail/Bank/Settings emitted regions and AH source coverage6 pass in both skins. Only twelve expected background/streak golden blocks changed across Quest, small-window and character fixtures; the unused historical bank fixture was not refreshed. Final source/Quest/small-window3 and unchanged character golden1 pass. The streak retains the existing resolved FDID/crop representation; an intermediate atlas-name change failed the existing source-art check and was removed.

Both-skin full-HD Quest/Mail/Bank/Settings before/after views and two comparison sheets were inspected; all four callers change visible background sampling without moving borders/buttons. Raid's flat-chrome control is byte-identical in both skins. Native10PASS/exit0 includes actual full-background/streak bounds. Engine/network check and extension build pass; formatter/manual Rust audit pass. Captured binary is enginec8c2d819f/toolkit06eb00c; subsequent unrelated Housing-only merge does not invalidate these helper pixels. Offline samples do not prove server actions or every caller. Exact commands/revisions/source/binary/image hashes live in `data/diagnostics/ui-questlog-window-tiling-2026-10-14/window-proof-ledger.json`; PNGs in `AgentShared/2026-10-14/ui-questlog-helpers/window-tiling-source/`. Earlier panel-merged captures are the unchanged-tiling before control. Lead owns atomic landing.

## RaidTarget row art and child strata (2026-11-13)

VERIFIED, LOCAL RETAIL SOURCE: `UnitPopupSharedButtonMixins.lua:2440–2452` attaches a 16×16 texture at the RIGHT edge of each raid-target button and anchors the label's right edge to the texture's LEFT edge. The None entry empties that same texture, so it retains the 16px slot.

VERIFIED, IMPLEMENTATION: `MenuRowIcon` represents the right-side slot and its optional texture. The shared builder nests texture art inside the row button, so it, the label, checked ticks and highlights inherit the popup's `FULLSCREEN_DIALOG` stratum. `unit_menu.rs` supplies index0 for None to preserve the blank slot.

VERIFIED, SCOPE: Retail creates RaidTarget entries as radio rows, while this change keeps the existing client row kinds and actions unchanged; it matches the source's icon placement only.

VERIFIED, TEST: `menu_primitives::unit_menu_marker_icons_inherit_popup_strata_and_follow_retail_right_alignment` passes in Modern and Forever, and the focused `menu_primitives::` integration module passes9/9. It checks popup/row/label/icon/tick/highlight strata, exact label-to-icon alignment, and None's reserved blank slot. `unit_menu::tests::target_marker_choices_are_nested_in_retail_order` passes1/1.

VERIFIED, LIVE: The private Forever client renders all eight marker textures at the right edge; the None row stays blank. The same 3× crop is `/syncthing/AgentShared/2026-11-13/menu-strata/after-self-menu-target-marker-3x.png` (1080×660), SHA-256 `90a2ca695da17b5309db6c57bb4f986943d97fc844bf9a3306528dd3376af411`. The live UI tree records the submenu root at `FULLSCREEN_DIALOG:60`, row at `:61`, and label/icon/highlight at `:62`; marker rows place the icon at x906 with width16 and the label's right edge at x906.

## Sources

- Local Retail `/syncthing/World of Warcraft/_retail_/BlizzardInterfaceCode/Interface/AddOns/Blizzard_UnitPopupShared/UnitPopupSharedButtonMixins.lua:2440–2452` — RaidTarget icon anchors and empty None texture.
- `godot/ui-model/src/ui/screens/menu_primitives.rs` and `godot/ui-model/tests/menu_primitives.rs` — shared row construction and behavioral coverage.
- `godot/rust/src/unit_menu.rs` — target-marker slot indices and unchanged entry actions.
- Private live tree `/home/osso/.local/state/game-engine/menu-strata-2026-11-13/client-ui-tree-submenu.txt` and crop `/syncthing/AgentShared/2026-11-13/menu-strata/after-self-menu-target-marker-3x.png` — rendered strata, alignment and visual proof.
- Retail `Blizzard_Menu/Mainline/MenuTemplates.xml:3,66`; shared `MenuTemplates.xml:4` — dropdown geometry/art/reset anchors.
- Retail `Blizzard_Menu/Mainline/MenuTemplates.lua` — MenuStyle1 backdrop alpha/insets.
- Retail `Blizzard_Menu/{MenuVariants.lua,Mainline/MenuVariants.lua}` — menu entry height, ticks, divider/highlight/submenu source art.
- Retail `Blizzard_FrameXML/Mainline/NavigationBar.{xml,lua}` — home, breadcrumb, overflow art/sizing and collapse decisions.
- `data/db2/1.60.1.70938/UiTextureAtlas{,Element,Member}.csv` and local `community-listfile.csv` — Forever c60 atlas sets, member IDs, authored crops and source FDIDs.
- `godot/ui-model/src/ui/screens/menu_primitives.rs` and `../ui-toolkit/core/src/atlas/db2.rs` — Style2 state atlas names and active-skin member resolution.
- Forever `Blizzard_Menu/{MenuTemplates.xml,MenuTemplates.lua}` — Style2 Background template and idle/hover/open state selection.
- `/home/osso/Projects/wow/wow-ui-sim/data/atlas.rs:16139,16156-16158` — Retail atlas slice metadata exported from the client.

## See Also

- [World map](../../specs/world-map.md) — shared navigation consumer.
- [Selection lists](../../specs/registry-bevy-ui.md) — registry rendering contract.
- [RegistryUi cross-host order](../investigations/registry-ui-host-layer-order.md) — why popup strata require CanvasLayer ordering across hosts.
