# UI System

Current UI uses `rsx!` WidgetDef authoring, `SharedContext` generation tracking, registry-authoritative frames and native Godot controls. The [generic-template contract](../../specs/ui-template-generics.md) defines shared mechanisms. Bevy projection notes below are historical.

## Core Primitives

**Screen + rsx!**: `ui_toolkit::screen::Screen` wraps a Dioxus component. Call `screen.sync(&shared, registry)` to rebuild only screens whose read types have advanced generation. No manual `mark_dirty()` needed.

**SharedContext**: insert any typed value with `shared.insert(state)`. Screens that read that type rebuild automatically.

**FrameRegistry**: authoritative store for named frames, logical ownership, authored native layout properties, focus, and input state. Bevy-computed bounds are read back only for observation. Named with `FrameName` (has `.0`) or `DynName(String)` for dynamic names.

**Native Bevy projection**: runtime `Node`, `ImageNode`, and `Text` entities project registry state. Bevy computes layout; native entities do not become an authored-state authority. The former `Sprite`/`Text2d` synchronization chain is inactive; no direct native-mode macro remains.

**Pre-compute negations**: `!bool_expr` doesn't work inside `rsx!` — do `let hide = !visible;` before the macro.

**Portable fonts and borders**: `FontRegistry::with_directory("data/fonts")` gives the engine an explicit authoritative font directory before `UiPlugin`; missing configured fonts do not select the toolkit default directory. Engine data supplies Friz Quadrata (FDID 615960) and Arial Narrow (FDID 615958). Login and character input borders resolve from `data/ui/Common-Input-Border-*.blp` (FDIDs 374201–374209), with generated login-button KTX2 assets also in `data/ui/`. See [deploy](../../deploy.md#other-platforms) for Windows status.

## Frame Hierarchy and Layout

`rsx!` and `Screen` author registry frames through `screen.sync(&shared, registry)`. Use `pos_type`, `pos_x`, `pos_y`, `left`, `right`, `top`, `bottom`, `translate_x`, `translate_y`, `margin_*`, `anchor: parent|screen`, and `width`/`height` `auto` or `fill`. Legacy `anchor { ... }` is rejected; arbitrary named-frame anchors, `setPoint`, and the registry layout solver do not exist. `AnchorPoint`, `anchor_position`, and `frame_position_from_anchor` were deleted in toolkit `e584425`; `AnchorTarget::Parent|Screen` remains. Character-select tests now assert computed bounds rather than anchor-point geometry (`6ad8cf75`). Raw Bevy input continues through registry hit testing, focus, text editing, and dispatch; arbitrary ECS mutations never feed properties back into authored registry state.

`setPos(x, y)` offsets from top-left with X right and Y down. `setPosType(relative|absolute)` and `setAnchor(parent|screen)` select native layout behavior. A `screen` layout parent does not change logical ownership, alpha, hiding, or removal. Strata and draw-layer ordering remain registry properties.

Nine-slice borders (`Common-Input-Border.blp`, 128×32, `edge_size: 12.0`) are set after the first `screen.sync()` because rsx! attrs don't cover all frame properties.

## Forever InsetFrameTemplate layer mapping

VERIFIED: Forever's flattened screens draw shared inset edges on `OVERLAY` above sibling artwork, while Modern retains the source `BORDER` layer. See [[forever-inset-frame-border-layering]] for the inset root cause and pixel proof. The populated CharacterFrame's separate outer PortraitFrame NineSlice proof is in [[forever-character-frame-outer-border]]. The race backdrop covering the retained model on reopen is a separate draw-order bug; see [[character-frame-model-reopen]].

## Shared native selection rows (2026-10-12)

[`selection_list.rs`](../../../godot/ui-model/src/selection_list.rs) authors selectable hit targets without UIPanelButton chrome. Each list draws the hover and selected art of the Retail template it copies (generic search rows: `search-highlight`/`search-select`; specific battlegrounds: `PvPMegaQueue` crops; PvP categories: `bluemenu-main`; dropdowns: quest-title highlight with radio/checkbox ticks; journals, auction, transmog, guild and profession rows: their own source highlights); the [spec template table](../../specs/selection-lists.md#templates) is the source of truth. Authored HighlightTextures use HIGHLIGHT. Shared menu rows draw `UI-QuestTitleHighlight` on BACKGROUND below their text and radio, with visibility tied to hover or focus. See the [menu primitive contract](../../specs/menu-primitives.md). Specialized rows retain their authored icons, subtext and selected art. Atlas resolution chooses authored Forever members for the same names; structure stays Retail. [Audit and exclusions](../../specs/selection-lists.md) distinguish implemented rows from absent arena/rated/LFG lists and real action buttons.

Godot projection opts these rows into native focus, Enter/Space activation and scroll-to-reveal. Focus/hover produce one highlight, not a second opaque base image. Each template declares its selected/hover blend independently; for example PvP rows use ADD while Mount/Pet highlights retain BLEND; single-line labels stay within row bounds. Model tests cover skin-independent selection through scrolling/refresh, disabled activation and retained action chrome. Native-renderer tests cover idle/hover/focus drawing and revealing clipped rows.

`godot/tests/selection_lists_live.gd` passed with private UDP5933 in Modern and Forever at engine `c0deeb3bd` (per-template art, merged with master `1feccd63d`) and protocol `deb73ac`: pointer selection, Down/Enter activation, scroll retention, guild-rank and outfit keyboard selection, rendered label ink and boss-row bounds. Thirty inspected before/after PNGs (maximum1280px) are in `/syncthing/AgentShared/2026-10-12/selection-list-ui/`; native logs and targeted check/test proof are in `data/diagnostics/selection-list-ui-2026-10-12/`. This is representative native proof, not a rendered census of every migrated screen. Headless compositor/audio warnings and an observed service/outfit FileDataId0 request remain outside the row rendering assertions.

## Authored blend metadata — Step 1 integration

The [generic-template contract](../../specs/ui-template-generics.md) routes XML `alphaMode` through the core `blend_mode` dispatcher into `TextureData.blend_mode`. Button state slots contain `ButtonTexture { source, blend_mode }`; independent source/mode attribute writes preserve either ordering. Default BLEND and explicit ADD are supported, not MOD/DISABLE/ALPHAKEY. Shared row construction emits its template's declared mode; the native [`parts.rs`](../../../godot/rust/src/ui/parts.rs) projection no longer selects materials by frame name, FDID or atlas allowlist. Specialized geometry remains until the ordered named-art slice.

R-cache distinctions matter: Minimap highlights omit alphaMode (BLEND); UIPanel close highlights explicitly declare ADD; QuestMap title selection is BLEND/default alpha1, not the former guessed ADD/0.4. Core4, model16, projection5 (including metadata-only state absence), shared20-template row1 and the intersecting currency1 controls passed on the integration branch. The strict native matrix reached42/42 and exit0 at engine `c1c7af6f6`, toolkit `0e758e8`, protocol `03cebdb`;42 original PNGs were inspected through bounded contact sheets, with separate masked-casting-FX detail inspection. This proves supplied offline panels in both skins, not realm/UDP or whole-engine parity. Step1 landed at engine `a982e08c7`+ and toolkit `e8c9f6f`. Local CASC supplied missing atlas/icon sheets declared in `godot/test-assets.txt`; no data files are committed. Step2 extends the same record with per-state crop/tint/alpha/Checked metadata.

## Authored button regions — Step 2

`ButtonTexture` now carries crop, tint, alpha, desaturation, dimensions and screen offset alongside source/blend. Normal/Pushed/Disabled/Highlight/Checked/DisabledChecked use the same attribute dispatcher and native image constructor. `ButtonData` selects enabled/disabled checked artwork without clearing the checked flag. Source writes preserve region metadata; invalid normalized values reject before mutation. Retail `UI.xsd:633` gives alpha1.0; GuildBank XML156 supplies Checked ADD; Perks XML897–908 supplies highlight0.6 and pressed offset(+1,+1); Minimap XML202/217 supplies disabled desaturation.

The Perks/Minimap state projectors and Housing drawer atlas-offset guess are deleted. Transmog declares hover dimensions when building its controls, replacing the post-sync size-repair loop. GuildBank selection binds a real checked region instead of rebuilding a selected texture and sweeping its name for overlay placement. Shared-red/UIPanel slice geometry remains for the ordered Step4 named-art migration; its parts consume the same region metadata. Core attrs RED3→GREEN21/21 at toolkit `bdf0338`; native projection30/30 and whole model integration1170/1170 (0 failures,7 existing ignored) passed before capture. Scoped cargo check and package format checks passed. Strict native16/16 produced16 inspected original1920×1080 PNGs across both skins at engine `1d857264b`, toolkit `bdf0338`, protocol `03cebdb`; no Godot errors. PNGs: `/syncthing/AgentShared/2026-10-21/ui-template-generics/step2-1d857264b/`. Perks hover strictly checks base rect[0,0,48,48]; real button_down changes it to[1,1,48,48], while the overlay stays alpha0.6 at the original rect. This proves the sourced Normal→Pushed offset, not a native texture-identity comparison. Minimap disabled-in/out, Housing drawer offset/alpha, GuildBank checked ADD and Transmog hover passed. These are supplied offline states, not realm/UDP proof. Lead integration gate remains separate; see [contract](../../specs/ui-template-generics.md).

## Named font inheritance — Step 3

[Template contract](../../specs/ui-template-generics.md): toolkit `font_object` resolves the supported Retail Roman font-parent chain into existing FontString data before local declaration attributes. Rebuilds restore inherited values when local overrides disappear; unknown names fail explicitly. Native projection keeps its existing font/shadow/outline path. The audited19 helper scopes use inherited objects; five already delegate to the common Bank label and are not separate render implementations. Local size/color/justification and approved skin art remain explicit overrides.

Source distinctions are material: book SystemFont_Large/Med1/Huge2 have no shadow, category GameFontNormalSmall inherits one, DamageMeter GameFontNormalMed1 inherits13px plus black(+1,−1), tooltip headers/body remain unshadowed14/12, and WorldMapTextFont inherits THICKOUTLINE. PlayerSpells roles pass their own object rather than a universal shadowed base. TabSystem width now measures the normal font, preserving sourced cap/padding/min/max rules; equal-length18-character `i` and `W` titles yield100/150 rather than both127. Actual missing-shadow, incorrect-added-shadow, missing-family and glyph-count REDs preceded fixes; new model3/core1 controls GREEN. Existing targeted consumer proof is recorded separately. Strict native38/38 passed at engine4d54697d4/toolkit4c6119b:19 supplied production scopes in both skins,38 original1920×1080 PNGs,0 Godot errors. Native checks cover unshadowed book/tooltip, Modern Meter13px/shadow, GroupLoot12px/shadow and WorldMap outline4. PNGs and inspection sheets: `/syncthing/AgentShared/2026-10-21/ui-template-generics/step3-4d54697d4/`. The native extension8f7bb5d14 is production-identical; later commits change only fixture controls/environment. Final scoped Spellbook14/projection-allocation2 tests and helper cargo check passed without compiler warnings; package format checks passed. Lead integration/visual acceptance remains separate. Autoscale and complete Retail pixel parity remain outside this slice.

## Named artwork layouts — Step 4 implementation

[Contract](../../specs/ui-template-generics.md): toolkit `button_art`, `art_layout`, `tab_art` and `three_slice` author the audited state presets, border/tab geometry and shared asymmetric/cropped/vertical allocation. Native projection consumes these records; the shared-red/Panel geometry markers, default-skin source allowlist and Trading Post button-image compositor are deleted. Close controls carry interactive states rather than normal-only texture children; cart art-kit suffixes are sourced once in core. Different PanelTop cropping and SystemTop rotation are preserved; Achievement Header/Minimal/glue variants are not merged.

Actual core/projection REDs cover absent presets, source-driven geometry, narrow cap crop, explicit skin policy, absent art-kit binding and unsupported ThreeSlice metadata. Model REDs cover short Dialog side anchors, rotated top-tab bottom anchors and missing close states. Final core6/model3/projection3 controls and24 scoped consumer/golden modules pass at engine2932e6933/toolkit76b7a2f. Strict `ui_template_art_matrix.gd` native60/60 covers30 supplied states in both skins; all60 originals are1920×1080, with0 Godot errors. Close hover/Pushed verifies owner-sized base/ADD highlight and a changed Pushed texture. Main inspected both overview/contact-detail sets. [PNGs](../../specs/ui-template-generics.md#tests-asserting-this-spec) include60 originals,2 overviews and3 details at `/syncthing/AgentShared/2026-10-21/ui-template-generics/step4-056eaed8e/`; native extension matches056eaed8e. Scoped helper check and package format checks passed without compiler warnings; lead acceptance remains separate. This is supplied-state named-art proof, not realm/UDP, whole-Retail pixel parity or retired-Bevy acceptance.

## Tooltip owner metadata — Step 5 partial

[Contract](../../specs/ui-template-generics.md): toolkit `Frame.tooltip` stores a `TooltipBinding` containing static enabled/disabled text, colors, source anchor/offset/wrap policy or a live provider key. The shared attribute path preserves these values, rejects unsupported anchors, and clears omitted bindings on rebuild. One ancestor walk resolves the nearest visible content owner; removed/hidden owners do not survive refresh.

The model's `GameTooltip::from_binding` converts source y-up offsets once into existing UI y-down anchors. SharedTooltipTemplates.xml12–15 reserves the first text slot for the header font even without SetTitle, so body-only content starts there rather than adding a blank heading. UIButtonMixin's disabled red title is a default, not a universal policy: PerksProgramElements.lua832–836 uses Highlight for Refund Unavailable; a real white-versus-red RED led to the shared explicit-color override. Existing numeric RED is the engine color constant, not a new claim about uncached Retail palette values.

An opted-in static binding uses `motion_scripts_while_disabled` to retain its ordinary hover content and owner anchor when disabled. The existing disabled text becomes a wrapped reason instead of replacing the tooltip; click and highlight state are separate. See [disabled LFG roles](follower-dungeons.md#disabled-role-tooltip) for the source and offline Forever proof.

All47 live provider identities are declared at owning widgets; the [contract](../../specs/ui-template-generics.md#step5-implementation-in-progress) tracks source offsets and role coverage. Native dispatch resolves the nearest binding once, dispatches only its exact provider key, refreshes live content and applies shared placement. The try-all array and provider ancestor/anchor copies are deleted. Hover-only tooltip metadata participates in clipped native picking without claiming clicks; actual Trading Post refund click routing still needs native proof. Trainer requirements remain live content rather than copied placement. Housing resolves actual declared category names, not stale Catalog prefixes.

At engine1a328dec5/toolkit3463e1f, scoped bridge controls pass2 model units,13 integration cases (including visible Auction tabs/sell preview and current Trainer requirements) and5 native-crate units (Housing identity plus window-stack controls),0 compiler warnings. Earlier core5/static-model4 and Currency3 proofs remain separately scoped. Strict real-GameClient fixture `ui_template_tooltips_live.gd` uses private UDP5993 and ten planned cases across both art skins. Modern5/5 passed at fixture67b49984d with extension7b1ae031d: same injected-pointer level10→11 refresh, Spellbook30451 Right, backpack Left and leave cleanup. Five original1920×1080 PNGs are under `/syncthing/AgentShared/2026-10-22/ui-template-generics/step5-67b49984d/`; this is partial native proof, not Step5 acceptance.

The first Forever default-anchor assertion exposed existing `GameTooltip::for_skin`: it rewrites Default to CursorRight from a legacy FlareUI policy. Retail `SharedTooltipTemplates.lua87–114` and `GameTooltip.xml242–247` keep Default at UIParent BOTTOMRIGHT(-9,+85); the art-skin rule requires that behavior in both skins. Shared regression67b65539a failed at Forever x841 versus1911 before engine9f1cddfae deleted the alternate API and every caller. Model2+integration14 pass, as do toolkitbaf28de's five lifecycle primitive controls; matched extension/CLI builds pass without compiler warnings. Strict real-GameClient10/10 passes at fixturebccd6d6df using the rebuilt9f1 artifact: both skins use Default(-9,+85), same injected pointer/motion serial refreshes level10→11→12, and spellbook Right/backpack Left/leave checks pass. Ten original1920×1080 PNGs are at `/syncthing/AgentShared/2026-10-22/ui-template-generics/step5-bccd6d6df/`; inspected overviews confirm painted skin changes and tooltips. Fonts/chrome/health-bar policy remain unchanged. This sampled bridge proof does not certify all47 providers or refund clicks. Specialized minimap/maps and lifecycle/Escape/sound consumer migration remain open.

## Lifecycle bindings — Step 5 partial

Toolkit `Frame.lifecycle` carries explicit show/hide/enter/click sound-kit IDs, stable hover identity, domain close-hook identity, bag/panel/special close group and source Escape priority. Strict attributes round-trip and clear on rebuild. Three ignored-binding/rejection REDs became eight core GREEN controls; a missing nearest-hover API RED then became nine GREEN controls, including child toggle/refund inheritance without false OnEnter after rebuilds.

Merchant observes its shared visibility edge from session state before native UI sync, resetting silently on world exit. Trading Post observes actual mounted UI after sync and preserves its exit close sound. ReadyCheck observes the existing shown listener after group UI sync and resets silently on teardown. Named model `LIFECYCLE_SOUNDS` constants supply both authored declarations and boundary observers; one native bridge calls existing kit playback. The copied booleans/edge comparisons are deleted. `RegistryUi::hovered_lifecycle_sound` uses nearest typed OnEnter metadata; ordinary/frozen products and child toggles retain stable logical ownership, replacing TP's sound-specific prefix classifier. Selection/locking and all other domain eligibility remain unchanged.

At enginee1f9b5547/toolkitd7bf4a5, model lifecycle consumers3 and native ReadyCheck source-eligibility/re-arm2 pass,0 warnings; core9 passed on identical toolkit production. These are CPU/compiler proofs, not decoded/live Merchant/TP sound acceptance. The26 domain close callbacks plus bags, source Escape registration/ordering and other audited mixin sound hooks remain open. [Contract](../../specs/ui-template-generics.md#lifecycle-descriptors-in-progress).

## Godot native UI scale (bounded)

Commit `364a29ac` applies `clamp(user_scale, 0.75, 1.5)` outside `InWorld`; `InWorld` uses `max(min(viewport_width / 1920, viewport_height / 1080), 2/3) × clamped_user_scale`. Each attached `RegistryUi` lays out in physical viewport divided by that effective scale, records that logical scale in the registry, and scales its projection root back to physical pixels. The FPS overlay and LogoutOverlay are intentionally separate unscaled CanvasLayers. The native `ui_scale.gd` fixture exits 0 for 0.75/1.25 slider persistence, resize recentering, category switching, Done, and physical-pixel slider/button input (`/tmp/claude/godot-ui-scale-green.out`); the pure scale helper is 1/1 GREEN (`/tmp/claude/cargo-ui-scale.out`). This is targeted development proof, not independent verification, visual parity, or full UI parity.

`GameClient::for_each_registry_ui` visits the same live hosts for click draining and scale propagation: account/login, mirror timers, menu, map, merchant, action/cast/book/tooltip, unit frames, and entrance bar. Startup sync precedes the first visible login frame; frame-end sync covers hosts created during the process tick and committed Options changes. `RegistryUi::sync_viewport` handles physical resize using logical size `viewport / effective_scale`. Spellbook, map, and merchant retain their authored logical placement and pointer conversion; the spell tooltip clamps its logical button rect to that same logical viewport, while entrance-bar placement and hover use logical screen/pointer coordinates. Raw FPS and logout overlays remain outside this traversal. The owned known-spell tooltip fixture RED with the old `34b12ea5` library placed its right edge at 711 px for an 800 px viewport; corrected `b63c64ec` GREEN clamps it to the edge while preserving bar/book casts and sound. Direct login, merchant, and reset-windows proof covers first-frame scale, Options 1.25→0.75→1.25, 1280/1920 fit, pointer clicks, and window placement (`data/diagnostics/ui-scale-*.log`). Entrance placement/hover conversion remains source-space proof: those fixtures do not show an entrance. The owned `sound-click` and `merchant-click` GDScript fixtures optionally save rendered PNGs when `GODOT_TEST_CAPTURE_DIR` names an existing absolute directory: known-spell tooltip at 1280 and 800 px, then Options at 0.75 and restored 1.25. Capture waits for `frame_post_draw`, rejects empty images/save errors, and prints the path, viewport, image size, control scale, and rect. Without the variable, neither fixture waits for a rendered frame. Final gate (`/tmp/claude/verify-ui-scale-all-owners-final.md`) PASS: owned-UDP Wayland/Vulkan Forward+ captures from the root viewport after `frame_post_draw` were inspected. Tooltip is visible at 1280×720 and ends exactly at x=800 after resize; Merchant Options is visible at 0.75 and restored 1.25 with physical-pointer input. PNGs are valid non-empty sRGB images with distinct rendered pixels. The retained `b63c64ec` native extension/fixture was used; `b63c64ec..HEAD` changes only later M2/combat Rust, so this is not a current-whole-engine artifact. Login first-frame/reset-headless evidence remains recorded; entrance behavior remains source-only. VSync Enabled cage, M2 warnings, and pre-existing Options description overflow remain outside this gate. Source: `godot/rust/src/{lib,sound_client,spell_tooltip,entrance_bar}.rs` and `godot/tests/{ui_click_sound,world_spell_click_flow,world_merchant_click_flow,options_reset_windows}.gd`.

## Native FontString bounds

Legacy `render_text.rs` bounds text to `frame.resolved_width()` and uses `LineBreak::WordBoundary` for horizontal justification; `word_wrap` only affects its height bound (`false` leaves height unbounded). `9c12ce9e` sets Godot FontString Labels to word wrap at their authored 370 logical px width, retaining full text and horizontal/vertical justification without clipping or widening rows. Depot `jcmsl5lx24` builds `9c12ce9e` with `native_input_fixture` (exit 0; existing `NativeWmoGroup::fdid` warning). The owned merchant Options runtime exits 0 and verifies actual descriptions, two visible lines for long text, 370-logical-px label width, row/content/root right edges, and non-overlap at 0.75/1.25 (`data/diagnostics/options-fontstring-wrap-green/merchant-click-runtime-short.log`); main inspected `merchant-options-125.png`. This is bounded rendered evidence for Merchant Options only, not pixel equality, all RegistryUi owners, or UI/conversion parity.

## FontString text markup — 2026-10-23

[Contract](../../specs/ui-template-generics.md#fontstring-text-markup): `ui_toolkit::text_markup` turns authored colour/link-display/escaped-pipe controls into display runs. The registry retains its raw source. [Native adapter](../../../godot/rust/src/ui/font_string_markup.rs) decodes once per measurement/drawing operation, so escaped pipes do not re-enter the lexer.

Godot keeps ordinary Label rendering for uncoloured strings and uses RichTextLabel only for explicit colour runs. Both consume the same raster font resource and shadow/outline conversion. Plain↔coloured replacement preserves descendant objects/local coordinates and refreshes visual parts; no panel name chooses this behavior.

Core concrete Kurog RED4→GREEN5 is recorded at toolkit550c5ca. The actual baseline Vulkan projection fails `markup must not paint its control bytes` (SO17bd1147, fixture079dd92dd); merged Rust4a05f8f71/toolkit8e75bdd, extension7d5fb0119a27, passes both-skin Vulkan display text, blue/white ink, reactive restoration, child lifetime and escaped pipes. Authenticated Kurog25033/25035 also passes blue/original-brown pixel contribution in both skins; the12-phase Adventure Guide run produced62 individually inspected fullHD captures. Evidence: `data/diagnostics/adventure-guide-pages-2026-10-22/post-master-native-markup.log` and `post-markup-inspection.json`; source/runtime identities remain explicit. Lead gate/inspection is separate; existing actor framing and the separately investigated hidden Journal key-summary label are not markup acceptance.

**COLOURED_FONTSTRING_TRUNCATION_UNSUPPORTED** names RichTextLabel's missing line-limit/ellipsis API. Plain-label truncation stays unchanged. Texture/atlas controls and link activation are excluded; no EJ title or actor-camera values are synthesized.

## Registry-native migration status

Registry-native UI was merged into engine `master` by `6fa018d6`; bounded native captures were made from engine source `4415f5fc` and toolkit `791b282`. They confirm the menu title y337–373 overlaps its panel y371–666 by two pixels and loading zone/tip labels remain above artwork while status/progress labels remain above the bar/fill. Earlier compatible captures establish local authentication to character select, UTF-8 username editing (`adminé`, byte cursor `7`), and sampled caret blinking. Evidence: `data/diagnostics/native-layout-api/{fixed-loading,fixed-menu,final-auth,final-caret}/`.

Proof remains revision-scoped: engine `965c462d` integration covers 887 cases; toolkit `bc901a6` covers 42 native-render cases; toolkit `821c2a0` covers 72 registry/attrs/Screen/diff/parser cases. The behavior-neutral toolkit `791b282` extraction has four focused native-render cases, check, and format proof; 36 affected engine cases cover the visual corrections. Global engine formatting still fails only on 104 vendor paths. `binrw` is locked at 0.15.2, resolving the former 0.15.1 future-incompatibility warning. Missing character assets prevent full character-screen rendering acceptance. Edit-box carets derive from `EditBoxData`, `blink_speed`, and `UiState.focused_frame`; no separate login form owns caret state. This is not full lifecycle, asset-complete, or final acceptance.

## Character-selection atlas loading

Character-list panel and card artwork remains registry-authored: `CharSelectUi` installs the existing `glues-characterselect-card-all-bg` nine-slice while card frames select their existing selected/unselected atlas names. Missing borders were an asset-resolution failure, not a character-selection state or 3D-scene issue.

`ui-toolkit::atlas::AtlasRegion.source` now distinguishes repository files from authored WoW FileDataIDs. The character-selection regions use `FileDataId(5648070)`: DB2 maps card members through `UiTextureAtlasID 2726` to a 1024×1024 atlas. The toolkit asks the engine `BlpLoader::ensure_texture` for that FDID, then CPU-decodes, materializes, sanitizes, and caches the cropped transparent-edge regions. Engine `4fffafcf` makes `GameBlpLoader::ensure_texture` delegate to `asset_cache::texture`, so an absent local BLP resolves from local CASC rather than the retired machine-specific `UICharacterSelectGlues.BLP` path. No opaque root background, logo overlay, card layout, camera, or 3D lighting changed.

Toolkit RED at `392de1c` reproduced the missing absolute-path load. Toolkit `437b606` passes nine focused atlas/render-texture tests for the 310×89 card, 60×60 panel border, 342×122 selected card, transparent RGB cleanup, and cache reuse after the resolver becomes unavailable. Engine `4fffafcf` then fixed its bridge to extract the atlas through local CASC. A cold-cache run recreated the exact FDID5648070 asset; current native capture at `a2b284bd` confirms the outer panel, selected gold card, and authored unselected dark card/rim while retaining the 3D scene. Exact Retail pixels are not claimed.

## Character-creation icon loading

Character-creation race and class metadata stores FileDataIDs, while retained `rsx!` widgets emit `texture_fdid`. `GameBlpLoader` resolves those authored assets through the local CASC cache; it never reads a machine-specific WoW export directory. Commit `11267c8d` maps all 22 race and 10 class icons to their exact community-listfile entries, including the Worgen portrait FDID `455993`. `charcreate_icon_source_tests.rs` covers local resolution, decode, and registry/native image content for the set. This documents source behavior only; current rendered character-creation acceptance remains separate.

## Character-creation customization atlas

Customization arrows and palette regions retain their existing atlas names and UVs, but the toolkit resolves `CharacterCreate.BLP` through authored FileDataID `1253496` rather than a machine-specific export path. `charcreate_atlas_source_tests.rs` compares eight materialized native crops with decoded local-CASC RGBA source pixels. Commit `1b48b132` changes only the atlas source; no artwork or crop geometry changed.

## Staged additional character-customization selections

`CharacterAppearance` retains the existing `sex`, skin, face, eye, hair-style, hair-color, and facial-style selectors. Shared protocol commit `9123a5f` adds owned `customization_choices: Vec<CustomizationChoiceSelection>`, where each value carries an authored `option_id` and `choice_id`. The vector is reserved for non-core options; it must not duplicate a core selector's option.

Engine commit `6ca0a28d` adapts barber snapshots, character export, and IPC status formatting to retain owned appearance values after the type ceased to be `Copy`. The character-creation UI selects one effective option/choice set: core selectors own their option; additional pairs own only non-core options. Mixed-effect choices retain their material/geoset output and show a category partial-support notice; unsupported-only choices are disabled. Requirement IDs remain metadata, not Retail unlock evaluation. Full acceptance is tracked in [[character-creation]].

## Layout invalidation

Registry mutations project authored native layout properties to Bevy. Bevy's layout pass computes bounds, which are read back solely for registry hit testing and measurement. Consult the [registry-backed Bevy UI spec](../../specs/registry-bevy-ui.md) for supported properties and lifecycle guarantees; this page does not preserve the removed anchor-solver behavior.

## Mutation publication

Toolkit `1072518` retracts a pending registry write when its final frame value is unchanged. The mutation boundary, rather than each caller, prevents unchanged size, visibility, alpha, text, and position writes from publishing dirty frames or native component changes. Real changes and existing repair paths remain publishable.

## Frame removal cleanup

Toolkit `7e0323f` resolves removed IDs before native despawn: it clears `FrameRegistry.focused_frame` and `UiState.focused_frame` when either points at a removed frame, then unregisters that frame's EventBus listeners. Addon unload therefore cannot leave stale focused EditBoxes or listeners while native subtree cleanup runs.

## Visibility and alpha invalidation

`ui-toolkit` `2dec7fe` leaves a frame and its subtree out of `render_dirty` when `set_hidden` or `set_alpha` receives values that leave the frame's stored and derived visibility/alpha unchanged. Actual hidden/alpha/effective-value changes still dirty their changed frames. `ff2acd0` makes `set_hidden` walk descendants once, calculating visibility then effective alpha at each node; conditional writes and stale-derived-value repair remain intact. `set_alpha` keeps its existing alpha-only propagation. Registry proof: 6 RED cases, then 28 GREEN cases after the `ecbd655` refactor characterization. No CPU or native claim.

## Text render reconciliation

Toolkit `c8fa209`/`c3a518a` retains full `sync_ui_text` reconciliation but compares the renderer-owned `Text2d`, layout, bounds, font face/size, color, transform, and anchor values before mutating their Bevy components. It preserves unowned `TextFont` fields and inserts a missing `Anchor` for externally altered entities. Toolkit `66e6d35` makes its crate-local properties borrow fontstring, button, and plain EditBox text; password masks remain owned with their existing UTF-8 byte-length asterisk semantics. `Text2d` receives owned content only at spawn or a real content repair/update. The same five characterization cases pass before and after; toolkit formatting/check/readability and supplied engine compilation evidence pass with [recorded provenance limits](../../../data/diagnostics/unchanged-writes-20260909/text-borrow/verification/final-report.md). No allocation benchmark, CPU, or native claim.

## Shadow text render reconciliation

Toolkit `3e6951d` applies the same compare-before-write policy to existing shadow entities: `Text2d`, layout, bounds, font face/size, color, anchor, and transform update only when their renderer-owned values differ. It reuses the main-text layout/bounds/font helpers, preserves unowned `TextFont` fields, retains full reconciliation and external repair, and does not alter existing shadow alpha semantics. Outline synchronization is unchanged. Toolkit `6802940` additionally borrows the shadow source text in its private properties, allocating only when spawning or replacing owned `Text2d` content. The refactor preserves contents, alpha, font, geometry, and traversal; the same three cases pass before and after, with toolkit formatting/check/readability and shared engine dev-build integration verified. See [integration proof](../../../data/diagnostics/unchanged-writes-20260909/shadow-borrow/verification/final-integration-report.md) for supplied build-provenance limits. No allocation benchmark, CPU, or native claim.

## Button nine-slice reconciliation

Toolkit `eebcf28` builds a complete desired `NineSlice` from immutable button state, then compares it before obtaining mutable registry access. `NineSlice` and `TextureSource` derive `PartialEq`, so equality includes texture variants, handles, edge arrays, colors, per-part textures, and UV rectangles. Settled buttons no longer enter `render_dirty`; state, hover, resize, and externally altered derived slice fields still reconcile through the existing full traversal. Three corrected RED/GREEN cases and independent toolkit/engine checks pass. No CPU or native claim.

## Nine-slice sprite reconciliation

Toolkit `67413da` reuses the shared quad visual comparison when reconciling existing nine-slice part entities. Unchanged `Transform` and `Sprite` values are not reinserted; real geometry, color, image, and UV changes still apply. Full traversal, externally altered or missing component repair, spawning, and stale-part removal remain unchanged. Four RED/GREEN cases and independent toolkit/engine checks pass. No CPU or native claim.

## Tiled sprite reconciliation

Toolkit `2b3c1f3` applies the shared quad comparison to retained tiled sprites. Unchanged `Transform` and `Sprite` values are not reinserted; tile discovery, real updates, external or missing-component repair, stale-tile cleanup, and registry dirty clearing remain unchanged. Four RED/GREEN cases and independent toolkit/engine checks pass. No CPU or native claim.

## Render-dirty clearing

Toolkit `f041c0e` checks `render_dirty` immutably before quad or tiled reconciliation clears it. Empty sets no longer falsely mutate `UiState`; nonempty sets drain at the existing points, after the existing reconciliation work. Four RED/GREEN cases and independent toolkit/engine checks pass. No CPU or native claim.

## Three-slice, border, and highlight sprite reconciliation

Toolkit `598ded9` routes retained three-slice parts, backdrop borders, CSS borders, and direct button-highlight overlay entities through the existing full-field `Transform`/`Sprite` comparison helper. Unchanged values are not reinserted; full reconciliation, real visual updates, externally altered or missing-component repair, and stale-entity lifecycle remain unchanged. The suite first recorded 4 failing settled-write cases and 8 passing preservation cases; all 12 current cases pass independently. The highlight evidence exercises its direct synchronization system, not default plugin reachability. No CPU or native claim.

## Button input reconciliation

Toolkit `e25eecc` first collects visible buttons whose `hovered` value differs from the current hit-test result, then mutates only those frames. Press/release handling remains ordered after hover processing and now enters its mutable path only on a left-button edge; disabled and already-correct states remain untouched. Hit testing, disabled hover behavior, pushed-button release reset, and actual hover transitions are unchanged. Five integration cases plus the adapted unit case pass after the five-case RED; independent toolkit/engine checks pass. No CPU or native claim.

## Primary-window synchronization

Toolkit `924ca23` checks primary-window dimensions against `UiState.registry` through immutable access before entering its mutable resize path. It retains the existing `> 0.5` tolerance, public startup helper, initial sizing, and `mark_all_rects_dirty()` resize invalidation. Actual `UiPlugin` verification records 5 passing cases plus toolkit format/check/readability: settled resource and visual state; input-last hover visuals; geometry repair; <=0.5-pixel resize preservation; and >0.5-pixel resize updates. The test executable provenance is weaker because compiler stdout/stderr and exit from its one compile invocation were not retained; the saved executable ran successfully, and standalone library checking passed. Bounded engine compilation integration is closed by a shared dev-feature test build that compiled and launched with this unchanged toolkit revision; its intentionally failing equipment assertion exited 101, so it is not an engine test/check pass. See [final integration audit](../../../data/diagnostics/unchanged-writes-20260909/ui-plugin-integration/verification/final-integration-report.md) for provenance limits. No CPU or native claim.

## Frame-order helper

Toolkit `1050abb` keeps the existing total order—strata, frame level, raise order, then unique frame ID—but uses unstable sorting because no two distinct frames compare equal. The visible-frame filter now computes effective size once after its existing visibility check. Returned order and membership remain unchanged; this does not add a shared per-update ordering cache or alter public synchronization APIs. The same three cases pass before and after (one new mixed-key/membership characterization and two existing z-order cases); toolkit format/check/readability and bounded engine compilation pass. The sort itself avoids scratch allocation, while frame/output collection and six independent renderer sorts remain. See [verification](../../../data/diagnostics/unchanged-writes-20260909/frame-order/verification/report.md) for the concurrent engine-source provenance limit. No allocator-count, CPU, or native claim.

## Shared plugin frame ordering

Toolkit `02a3049` prepares one ordered ID list/index map for the six plugin consumers; public standalone systems still prepare fresh local order and share the same rendering bodies. Named `UiRenderSet` stages replace function-relative ordering against the plugin variants. `Prepare` includes window/layout/button preparation before the render-gated snapshot producer. See [[ui-frame-order]] for the contract, 39-test verification, source-audited work bound, and compatibility limits. This does not start Bevy UI migration or establish CPU savings.

## Widget Types

19 widget types matching wow-ui-sim: Frame, Button, CheckButton, Texture, FontString, Line, EditBox, ScrollFrame, Slider, StatusBar, Cooldown, Model/PlayerModel/ModelScene, ColorSelect, MessageFrame, SimpleHTML, GameTooltip, Minimap. See [ui-addon-architecture.md](../../ui-addon-architecture.md) for the full capability matrix.

## Development hot reload

`ui-toolkit` `808117a` moves queued attribute hot-reload patches out of `Screen::sync()` into `UiPlugin` polling once per real-time second in debug builds. Normal shared-state rebuilds, anchor resolution, and auto-sizing stay immediate. Reload is attribute-only for existing named frames; structural reload remains unsupported. A queued edit can take up to one second to appear; no CPU or native UI claim is made.

`ui-toolkit` `a118e8c` collects each screen subtree’s frame IDs once per `Screen::sync()` and reuses them for FontString and EditBox auto-sizing. It adds no cache or change-driven policy. Four characterization tests pass before and after the reorder; no RED or CPU claim.

## Character-creation shared-state updates

`14f4a691` compares the complete character-creation view model before inserting it into `SharedContext`, including focus, labels, and swatches. `screen.sync()` remains unconditional for fresh/replaced screens and normal layout updates; hot-reload polling is now separate. Three focused tests cover settled and changed output; CPU savings are unmeasured.

## Login shared-state updates

`70f14c2a` checks the four login shared values before reinserting them, so unchanged status, connection, realm text, and realm-selectability do not advance dependency generations. `screen.sync()` remains every update for fresh/replaced screens and normal layout updates; hot-reload polling is now separate. Three focused tests and a development compiler check pass; CPU savings are unmeasured.

## Spellbook and action bars

Server data (TalentChannel/CombatChannel, see game-server `class-progression.md`) lands in `player_spells` resources: `KnownSpells` (learn order), `ActiveSpecialization`, `ActionBarSlots` (120 slots), `SpellCooldowns` (per spell + GCD) and `SpellChargeStates`. Timers tick in `Update` only while running. `SetActionButton` requests are applied locally because the server does not answer accepted ones.

- **Spellbook** (`ui/spellbook_*.rs`, `ui/game_plugin.rs`). `SpellbookUiRuntime` is a production non-send resource. `P` (`ToggleSpellbook`) toggles `WindowId::Spellbook` in the window manager; the root `SpellBookRoot` is hidden when closed and the frames are torn down on leaving InWorld. Tabs are General, the class and the active non-Initial spec (grouping rule in [[spell-catalog]]). Rows `SpellBookSpell<i>` show catalog icon, name, subtext and a Passive badge; actives sort before passives. Clicking an active spell casts it; passives do not cast.
- **Action bars** (`rendering/ui/action_bar_slots.rs`). Buttons are `ActionButton<bar>_<button>`; bar b button n is slot `(b-1)*12 + n-1`. Bars 1–5 show slots 0–59; 60–119 are stored only. Each button has `Icon`, `Cooldown` (vertical wipe, not radial), `CooldownText` and `Count` (charges when max > 1). Keys 1–12 (World mode) cast bar 1; a click casts. Casts send `SpellCastIntent` with the current target's server entity (`ReplicationMirrorMap`), or none.
- **Cooldown display.** The longest of spell cooldown, empty-charge recharge and GCD. The GCD covers spells whose catalog `gcd_ms` > 0 and shows no text. Category cooldowns only reach the spell named in the update.
- **Tints.** Red when the target is past max range (hostile range for NPC targets, friendly otherwise; 0 means 5 yd; spells with both maxima 0 never tint). Blue when an unconditional cost exceeds the local `UnitPowers` entry, in raw units: `flat + pct% × base`, base = `shared::formulas::base_mana(class, level)` for mana and the pool max otherwise.
- **Drag and drop.** Dragging a non-passive spellbook row past 4 px puts it on the cursor (`ActionDrag`, `UiInputMode::Drag`, `ActionDragIcon`). Dropping on a slot sends `SetActionButton`. Bars are locked: moving a slot needs Shift. A slot dropped on another slot swaps both; dropped elsewhere it is cleared.
- **Tooltips.** Spellbook rows and action buttons show the catalog tooltip: name, subtext, cost (display units, e.g. rage /10) with range, cast time with cooldown or charges, and the rendered description wrapped at 46 characters.
- **Not wired.** `Item`/`Macro` slots render empty. Spellbook rows show no cooldowns. There is no Escape close or micro-button hook for the spellbook yet.

## Minimap tracking collection## Minimap tracking collection

`d319f9cf` collects tracking icons only after the existing grid/pixel redraw check. Frames that will not redraw no longer scan tracking entities or allocate the discarded point list. Redraws still use current tracking inputs; redraw policy and stationary-icon refresh behavior are unchanged. Thirty-eight scoped tests pass before and after this semantics-preserving reorder; no CPU claim.

## Minimap coordinate updates

`b0f4a006` caches exact raw X/Z coordinate inputs and the formatted string. Static positions skip formatting; replacement frames and external text edits reuse the cached text for correction. The displayed rounding, including signed zero and ties, is unchanged. Seven scoped tests pass; CPU savings are unmeasured.

## Nameplates

Name text is an unparented `Text2d` overlay on the existing `UiCamera` layer. `Camera3d::world_to_viewport` projects the actor's world anchor, then the UI camera converts the logical viewport point to its 2D world. The old text was parented into 3D actor space on layer0, but Bevy's sprite/text queue renders only `Transparent2d` camera phases; it never reached the 3D image. Layer changes alone cannot fix that.

`NameplateOwner` is a linked ownership relationship, separate from transform parenting, so actor despawn removes its overlay label. NPCs use authoritative `Npc.name`; players use their name. Font sizes remain20/24 logical pixels, distance fade uses the owner world anchor, and hidden owners, off-screen/behind-camera anchors, UI stage, `--no-ui`, and HUD toggles determine one final visibility write. Position/global pose and final color update only when changed. Quest indicator M2s stay in their original world-space billboard path.

Health bars remain world `Plane3d` meshes, preserving their existing 3D depth/occlusion path. At `b7efbad5`, the health-bar root calculates its rotation before transform propagation from current hierarchy transforms. At `7b316396`, it instead aligns that mesh to the camera screen frame and derives parent-local X/Y scale from projected unit tangents. The result is an 80×8 logical-pixel bar across camera zoom, viewport, DPI, and FOV changes even under rotated/nonuniform actor transforms. The actor-relative anchor, depth/occlusion path, foreground fill, colors, visibility, and lifecycle remain unchanged. The detached label projects the bar's four world corners, uses the projected top edge as a `BOTTOM_CENTER` anchor, and leaves a 4-logical-pixel gap. When bars are hidden, absent, or `Health` is removed, it restores the existing centered owner-height anchor; fade, color, ownership cleanup, UI/`--no-ui`, and HUD-toggle behavior remain unchanged.

At `045d82d9`, 24 focused UI tests pass: 16 health-bar tests, two player/NPC bar-edge tests at DPI1/2, and six existing projection/fade/visibility/lifecycle tests. The actual equipment attachment regression also passes at `5e5b2574`. Test-only GPU commit `4475ce04` proves the Health-before-Npc ordering renders yellow glyphs and a green bar with a compact 1–16-pixel glyph-ink gap. Independent verification passes current dev-bin checking and changed-file formatting; whole-tree formatting still differs only in 104 unchanged vendor files. The one-time approved 59.173-second native run captured front/side/rear actor-yaw views; OCR and cropped inspection confirm names remain present, bars face the camera, and spacing is compact. Those filenames do not establish exact camera-facing angles. Logs and captures are under `data/diagnostics/equipment-nameplate-alignment-20260909/`. The pre-`7b316396` native captures do not cover zoom-invariant bar size. Current proof adds 18 focused health-bar tests, including eight projected-corner zoom/FOV/DPI/nonuniform-parent cases at 79.988–79.997×7.999 logical pixels; two name/bar-gap tests; and two GPU tests, including 5/10/20-distance zoom frames with fixed glyph dimensions. No new full native game run or performance claim is made. Target-first full/compact combat framing is a separate [design proposal](../../nameplate-research-2026-03-27.md), not implemented by this text projection correction.

## World NPC Picking

Left-click targeting and right-click interaction use the 3D camera, not an unfiltered camera query. The initial `cb2d169f` controller-specific filter was broadened to `Camera3d` so selection-debug cameras without `WowCamera` remain supported. The UI/FPS camera remains present alongside the world camera, including `--no-ui`; requiring a single camera across both silently prevented picking. The final focused proof passes two real mesh-raycast tests with the UI camera, initialized world projection, and an NPC child mesh. `--no-ui` intentionally suppresses health bars, as user-confirmed; world selection does not depend on showing them. Existing UI hit-testing policy is unchanged. Native click verification remains pending.

## Unit Frames

Player and target frames are Retail's 232×100 portrait-on frames (`UI-HUD-UnitFrame-Player-PortraitOn` 198×71, `UI-HUD-UnitFrame-Target-PortraitOn` 192×67, centred) with every slot at its `PlayerFrame.xml`/`TargetFrame.xml` anchor; target-of-target and focus keep the portrait-off art (`UI-HUD-UnitFrame-Player-PortraitOff`, 133×51), ToT/focus right of the whole target frame. [Native boss encounters](boss-encounters.md) now own five target-style classification portraits and their bounded live proof; fixed-slot/right-managed layout remains partial. Geometry lives in `ui/screens/inworld_unit_frames_layout.rs`, in UIParent units (verified: 2026-10-02):

- **Portraits** (`godot/rust/src/unit_portraits.rs`, `SetPortraitTexture`, UnitFrame.lua:188). `PlayerPortrait` 60×60 TOPLEFT (24, -19) under `UI-HUD-UnitFrame-Player-Portrait-Mask` (FDID 4682541); `TargetFramePortrait` 58×58 TOPRIGHT (-26, -19) under `CircleMask` (FDID 3528314) inset 1 px. The unit's current appearance (`WorldUnits::unit_appearance`, so target swaps, equipment and display changes re-render) loads as a detached visual into an own-world `SubViewport`, framed by the base M2's portrait camera (camera type 0, first key, M2 versions 272–274; a FoV track without a key in that sequence uses WebWowViewerCpp's default diagonal FoV 1.0 rad, animationManager.cpp:1265, as `1000764.m2` humanfemale_hd does), drawn over black and masked by the mask's alpha in a canvas shader. Like Retail's portrait texture the render is a still: the model's process is disabled (it keeps the pose it was built in) and the `SubViewport` draws once (`UpdateMode::ONCE`) when the model changes, is removed or the slot resizes, then stays idle. Measured live at Milly Osworth (1000764): the target portrait viewport cost 0.121 ms CPU / 0.096 ms GPU every frame before, 0 over 240 frames after (`data/diagnostics/portraitstill-2026-10-02/{red4,green}/run.log`). Detached visuals are per request (`cancel_detached_visual`) so the character sheet and both portraits coexist. Gaps: the rare `UI-HUD-UnitFrame-Target-Rare-PortraitOn` frame texture is not drawn. Live: `godot/tests/portrait_live.gd`, `data/diagnostics/portrait-2026-10-02/`.

- **Modern preset anchors.** Retail's Modern Edit Mode preset puts PlayerFrame BOTTOMRIGHT at UIParent BOTTOM (-300, 250) and TargetFrame BOTTOMLEFT at BOTTOM (300, 250) (`Blizzard_EditMode/Mainline/EditModePresetLayouts.lua:231-257`). Both frames are 232×100 (`PlayerFrame.xml:15`, `TargetFrame.xml:144`) and draw their health bars at:
  - Player health bar TOPLEFT (85, -41), set by `PlayerFrame_ToPlayerArt` (`PlayerFrame.lua:697`).
  - Target health bar BOTTOMRIGHT at the frame's LEFT + (149, -10) for normal and elite units, set by `CheckClassification` (`TargetFrame.lua:417-419`). This overrides the XML default (148, 2) (`TargetFrame.xml:218-220`), which is 12 px higher.
  - The two health bars mirror about the screen centre, and the target's sits 1 px higher, as in Retail. Minus-mob targets (`TargetFrame.lua:390`) are not modelled.
- `PlayerCastingBarFrame` is centred, bottom 152 (clears two action bar rows). Target-of-target and focus sit right of the target, top-aligned. `PartyFrame` sits 12 px left of the player frame, level with its bottom.
- **Class bar.** `PlayerSecondaryResourceRow` follows `PlayerFrameBottomManagedFramesContainer`: its top is 4 px below the mana bar and its centre 61 px right of the bar's left edge (`PlayerFrame.lua:716,758`). Each bar is centred, with its `topPadding`/`leftPadding` (e.g. Arcane Charges `topPadding` 7, `MageArcaneChargesBar.xml:134`); the rune frame's offsets and size are in its 0.95 scale. Bars are chosen by class (`status::ClassBar`, the `class` KeyValue) and gated by `spec` (Arcane 62, Windwalker 269; `ClassPowerBar.lua:82-83`), the druid Cat Form check (display power Energy, `DruidComboPointBar.lua:3-12`) and `requiredShownLevel` (soul shards from 10, `ShardBar.xml:161`) (verified: 2026-09-30).
- **Class bar art and animation** (`ui/screens/class_bars/`). `anim.rs` plays Retail `AnimationGroup`s on a point's textures: alpha keys (latest-starting key wins), flipbooks, translations, rotations (the toolkit `rotation` attribute), REPEAT/BOUNCE looping, `setToFinalAlpha`, and `Stop` holding the reached alpha only under `setToFinalAlpha`. Texture alpha and visibility persist between groups like region state. One module per bar ports its template and mixin: `rogue` (13 charged/full transitions), `druid`, `monk`, `shards` (Destruction-only fragments via `FillIncrement` Inc1-9, deplete A/B/C by old fill, in-combat full `readyLoopAnim`), `essence` (Filling/FillDone/Empty/Full/Depleting frames, partial fill from received `partial` + regen, 0 regen reads 0.2/s as in `EssenceFramePlayer.lua:33-36`), `runes` (spec art sets, fill/ending/empty/deplete groups, `CompareRuneButtons` ordering, `-LevelBar` cooldown swipes drawn by Godot `TextureProgressBar`), `paladin` (holder and five runes, SpellReady from 3, readyLoop chained on `OnFinished`), `arcane`. `ClassBarAnimator` runs a bar's `UpdatePower` only when its received power changes and ends finished groups every frame. Received data (`ClassBarResource::for_player`): `PowerEntry.partial`/`regen_per_sec` (per displayed unit), `UnitPowers.charged_points`, and `UnitRunes` per-rune recharge; without `UnitRunes` runes take retail `ShowAsEmpty`. Druid Cat/Bear Form switch the display power, so the combo point bar follows the form; the server does not yet give players a form `ModelDisplay` (verified: 2026-09-30). Live proof: `godot/tests/class_bar_live.gd`, captures and CASC composites in `data/diagnostics/classbars-2026-09-30/`.
- Each frame: name and level row, health bar, primary power bar. The player frame adds the class bar and the combat/resting icons.

Data: health from `Health`; powers from replicated `UnitPowers` only (the first bar-type entry is the power bar, the first pip-type entry the pips). `UnitPowers` values are raw DB2 units; display divides by `PowerType.csv` `DisplayModifier` (`status::power_display_modifier`): Rage, Runic Power, Soul Shards, Lunar Power, Pain ÷10, Insanity ÷100. Pip resources: Holy Power, Combo Points, Chi, Soul Shards (tenths kept for fragments), Arcane Charges, Runes, Essence. Bar colours are Retail `PowerBarColor`. `CharacterStatsSnapshot.secondary_resource` uses the same `SecondaryResourceEntry::from_unit_powers`.

Target name is `Player.name` or the replicated `Npc.name`. Level is `UnitLevel`; a unit 10+ levels above the player shows `??`. The player's own level uses `UnitLevel` when present, otherwise the character list (the server does not yet put `UnitLevel` on players). Reaction colours the target health fill with `FACTION_BAR_COLORS`: how the target's `UnitFactionTemplate` regards the local player's, using `FactionTemplate.csv` (build 12.1.0.69933) and the pure `faction_reaction::reaction` (TrinityCore `GetFactionReactionTo` template rules: explicit Enemies/Friend lists, then Enemy/Friend/FactionGroup masks, then `HOSTILE_BY_DEFAULT` 0x2000; no reputation). Neutral when either side has no known template. The module is dependency-free so it can move into shared-protocol.

Focus: `targeting::FocusTarget` is set by the `SetFocus` message (`CurrentTarget`, `Unit(entity)`, `Clear`), for `/focus` and the unit-frame right-click menu (`UnitFrameContextMenu`: Set Focus, Clear Focus, Close). Target-of-target reads the target's replicated `UnitTarget` (server entity bits), mapped through `ReplicationMirrorMap::server_to_main`.

## UIErrors source hold — bounded proof 2026-10-16

Verified: 2026-10-16.

`Blizzard_UIErrorsFrame/Mainline/UIErrorsFrame.xml:3` sets displayDuration2/fadeDuration.5/fadePower3; complete caller Lua and cache duration-setter search find no override. `ui_errors_data.rs` now changes only `ERROR_HOLD_SECS`3→2. Existing linear fade remains a named source-curve gap, not a complete MessageFrame implementation.

- Model genuine RED2→GREEN4 integration tests: messages are opaque at2, fading at2.25, removed at2.5; duplicate reset does not add a line. Existing registry fade expectations move to2.25.
- Debug-only `error_hold_preview.rs` runs real add/tick/screen projection with supplied elapsed values. Both skins cover new/held/fading/expired/repeat: ten native cases, two message colors/texts each. Baseline still rendered fully opaque at2.25/2.5; corrected2.5 contexts are blank.
- Ten full-HD before/after pairs: zero RGB changes outside error lines; new/held/repeat six pairs identical, fading/expired four pairs each change1652 pixels. Both five-row comparison sheets plus Modern fading/Forever expired full contexts inspected.
- Local proof/commands/binary/PNG hashes: `data/diagnostics/ui-questlog-error-hold-2026-10-16/error-hold-proof-ledger.json`. PNGs: `AgentShared/2026-10-16/ui-questlog-error-hold/`.
- Excludes wall-clock cadence, source fadePower shape, admission/throttling/repeat flash, fonts/shadows, temporary Barbershop reanchor and full HUD parity. Existing three-line cap/order/color policy is preserved, not newly source-certified.

## Combat Feedback

- **Player cast bar.** `CastingState` mirrors the `LocalPlayer`'s replicated `shared::casting::CastState`. A changed component resyncs name, id, duration, elapsed, channel and interruptible flags. The bar advances locally between snapshots, and a server cast stays up until the component is removed. A `CombatLogEvent` `Interrupt` whose target is the local player shows the Retail red "Interrupted" bar for 1 s. Gather casts are client-started (`spell_id` 0) and use the same state while no server cast exists. There is no spell icon yet.
- **Floating combat text.** `rendering/ui/floating_combat_text.rs` draws one unparented `Text2d` overlay label per `FloatingCombatTextStack` entry, 3.5 world units above the unit. Projection reuses the nameplate path (`world_to_viewport` → `viewport_to_overlay`). Labels rise at 60 px/s, fade over the last 30% of 1.5 s, and are coloured by `CombatTextKind`: physical white, spell yellow, heal green, avoidance grey. A crit keeps its kind colour at 1.5× size. Labels are linked-owned by the unit, so they despawn with it. Surplus labels despawn when texts expire.
- **FCT producers and dedupe.** `CombatEvent` and `CombatLogEvent` go through one `combat_text` conversion. Neither message has a hit id, so the same hit cannot be matched across the two streams. Rule: after the connection delivers any `CombatLogEvent`, only that stream feeds FCT, and `CombatEvent` feeds just the combat log. The flag resets on network-world reset. Retire the `CombatEvent` FCT path when the server stops sending `CombatEvent` (it currently sends it for melee and death only).
- **Error text.** `UIErrorsFrame` sits top-center (Retail 512 wide, TOP −122) with `UIErrorsFrameLine1..3`, newest first. Each line uses the [source hold/fade boundary](../../specs/gameplay-panel-fidelity.md#uierrors-message-hold); the fadePower curve remains unqualified. Re-adding a shown message resets its timer and does not stack a copy. The frame is fed by `CastFailed`, and `detail` overrides the text when present. `CastFailReason` maps to text in `ui/ui_errors.rs::cast_failed_text`: `OutOfRange` "Out of range.", `InvalidTarget` "Invalid target", `OnCooldown`/`OnGlobalCooldown` "Spell is not ready yet.", `NoTarget` "You have no target.", `CasterDead` "You can't do that when you're dead.", `CantCastWhileMoving` "Can't do that while moving", `TooClose` "Target too close.", `SpellInProgress` "Another action is in progress.", `NoChargesRemain` "No charges remain.", `NotInFront` "Target needs to be in front of you.", `SchoolLockedOut` "Can't do that while silenced". `NotSupported` gives "That spell isn't available yet.", which is not a Retail string: it means the server cannot execute the spell. `Stunned`/`Silenced`/`Pacified` give "Can't do that while stunned/silenced/pacified". `NotEnoughResource` gives "Not enough <power>." from the failed spell's first unconditional `SpellCatalog` cost, else "Not enough power." These strings come from memory of Retail GlobalStrings and have not been checked against a GlobalStrings dump.

## Windows and HUD Edit Mode

`WindowManager` (`src/window_manager/`) is the only open-state owner for in-world windows; scene frames read `is_open(WindowId)` for visibility. Classes follow the plan's UIPanelLayout table (Panel ×2 in slots L/R, Wide exclusive with panels, bag Containers). Screen rebuilds reset authored positions, so `place_windows` rewrites root positions every `PostUpdate` before `UiRenderSet::Prepare`, writing only changed values. Raising a window sinks the lower windows' whole subtrees by 32 frame levels instead of writing `raise_order`: children sit at deeper levels than roots, so a root-only `raise_order` cannot put one overlapping window above another. Title-region drags save per-character positions in `ui_layout.ron`. Native Options resets only the selected character's canonical `window_positions` entry, preserving other characters, account-wide edit-mode layouts, and Options modal persistence. Final bounded review PASS (`/tmp/claude/verify-native-window-reset-final.md`) confirms authenticated equipped ID 17 removal, ID 18/edit-layout/modal retention, and fresh-process read; canonical authored customization inputs remain in use. Fixture lighting rows only satisfy startup parsing and do not prove lighting. Native managed-window movement remains absent. Contract: [window manager spec](../../specs/window-manager.md).

F10 edit mode (`src/edit_mode/`) moves HUD elements registered by root frame name. It overrides position with `anchor: screen` and restores the captured authored layout when a placement is removed. Layouts are account-wide with the active one per character. Contract: [HUD edit mode spec](../../specs/hud-edit-mode.md).

## World Builder Sidebar

The opt-in `--world-builder` plugin adds an InWorld diagnostic sidebar without changing normal runs. Its `Screen` reads a stable `SharedContext` view model, uses entity-derived frame names, preserves EditBox focus across rebuilds, and handles pagination in the engine because `ScrollFrame` is passive. F9 is a fixed visibility toggle. See [[world-builder]].

## UI Automation

JavaScript-driven automation for testing UI flows:

```bash
LOGIN_USER=alice LOGIN_PASS=secret cargo run --bin game-engine -- \
  --server 127.0.0.1:5000 --state login --run-js-ui-script debug/login.js
```

Available API: `ui.click(name)`, `ui.type(text)`, `ui.key(name)`, `ui.waitForState(name, secs)`, `ui.waitForFrame(name, secs)`, `ui.dumpTree()`, `ui.dumpUiTree()`, `env.NAME`.

## Runtime scheduling

Commits `1a8c6d58`, `cd47743e`, `9a6b6679`, `ae222f0e`, `e9b81652`, and `fc99128b` remove the combined clean UI frame path: screen sync and pointer hit-testing require relevant changes; automation requires queued work; addon application runs after load/reload; watcher handling sleeps through clean frames; spell cooldown timers tick only while one runs. Rendering, active interaction, and active presentation remain render-frame-driven.

`ui-toolkit` `0f5d81c` keeps that per-frame visual synchronization but avoids replacing an existing `Transform` or `Sprite` when its computed value is identical, for ordinary and nine-slice backdrop quads. It compares all sprite fields written by the sync path; genuine layout, color, texture, clipping, and default-value updates still write immediately. It does not use `render_dirty` as a skip gate and does not change rendering cadence. Tests through `3eb9aa7` cover unchanged ordinary/backdrop values and changed geometry/color/texture/default behavior. CPU gain remains unproven; native comparable measurement is required.

Character-select commit `1262fc58` compares character-list/selection, campsite, and delete-confirmation shared state before reinserting it. `screen.sync`, post-setup, and focus flow remain active; three focused tests cover settled and changed generations. This is mutation-boundary proof, not a whole-engine CPU claim.

Engine commit `6edcdc91` similarly runs nameplate and quest-indicator HUD visibility synchronization every `Update`, but uses `Visibility::set_if_neq` so components already at the requested state are not marked changed. Commit `6637a6d2` composes kind/colorblind RGB and distance alpha before one `TextColor::set_if_neq` write. It replaces the separate base-color and fade writers, which reset and restored alpha each frame with unordered final output. Seventeen focused tests cover settled faded plates, real camera/distance/color changes, newly added plates, and missing/nonunique camera behavior. This supersedes the base-color-only comparison in `0357727b`; whole-engine CPU savings remain unmeasured. Focused tests also cover unchanged components and HUD show/hide toggles on each update.

Commit `275bd84c` applies equivalent comparisons to world health bars: unchanged health preserves the foreground transform and material color, while unchanged HUD visibility preserves `Visibility`. Health and HUD changes still update immediately. Commit `56f82791` retains nameplate, quest-indicator, and health-bar billboarding every update but only writes a rotation when the camera-facing result differs. It preserves transform translation and scale. Six focused tests follow four behavioral RED failures. These are mutation-boundary proofs, not whole-engine CPU claims.

## Keybindings

Configurable bindings cover in-world gameplay: movement (forward/backward/strafe/jump/run/autorun), camera (turn/pitch/zoom), targeting, action bar slots 1–12, audio mute. Fixed (non-bindable) inputs: LMB+RMB chord, login/charselect/menu screen keys, debug controls. See [keybindings-scope.md](../../keybindings-scope.md).

## In-World Diagnostic Stage Boundary

Pre-`Ui` cumulative stages must not build or synchronize game UI. The empty-stage client produced **853,196** repeated `UIActionBar.BLP` blacklist lines (**75.9 MB**) because `UiRenderEnabled(false)` originally gated only the inner render systems; frame builders, registry/layout work, texture-related frame processing, button input, and game-UI observers still ran.

`game-engine` commit `508891a6` gates in-world UI builders and sync systems with `inworld_scene_stage_allows_ui`, including minimap, action bars, unit frames, frame plugins, group frames, game-menu in-world paths, quest sparkles, and nameplate/health-bar observers. Cursor and addon/panel-style processing are also stopped before the `Ui` stage. `OnExit(InWorld)` teardown remains unconditional.

`ui-toolkit` commit `50e4a17` adds default-enabled `UiProcessingEnabled` around the complete chained `Update` UI schedule: screen-size synchronization, layout, button nine-slice conversion, render systems, and button input. `UiRenderEnabled` remains the inner render-only gate; the standalone Bevy FPS overlay is separate and remains active for existing pre-`Ui` stages.

Engine commits `a60cbc38918ec27c730a2166fb8312223501fb6b` and `c299491b` add opt-in `--no-ui`, which disables toolkit processing, quad rendering, text rendering, and world-space HUD visuals for every stage while forcing the numeric FPS counter visible and keeping its frame-time graph hidden despite saved HUD/menu settings. It retains UI plugins/resources for dependent systems and leaves 3D rendering intact. Without the flag, defaults and pre-`Ui` diagnostic behavior are unchanged.

The shared UI gate also hides the sky clock and blocks health-bar/player-nameplate/NPC-nameplate observer creation before meshes, materials, and visible default entities are created. This prevents observer output surviving after its update systems are disabled.

Machine-side proof at `/tmp/claude/game-engine-perf/pre-ui-empty-508891a6-live.json` used behavior commit `508891a6` and toolkit commit `50e4a17`: the client reached connected `InWorld` with one link, one local player, and 133 remote entities. The toolkit UI tree and `MainActionBar` filter were empty; stderr contained zero `[UI]` lines and zero `UIActionBar.BLP` blacklist lines, with no font panic, GPU OOM, device-loss, or panic mentions. `ping` and `performance` remained responsive. The client was left running for visual inspection at capture time; current live-client state and the launch gate are tracked in [[procedural-cloud-regeneration]]. The three recorded performance samples are not comparative evidence and do not establish an FPS improvement.

Commit `8cac2b03` first disabled only the FPS frame-time graph at startup in strict Empty, but that setting was later overwritten by `apply_loaded_client_options`, `sync_hud_visibility_toggles`, and `apply_snapshot_to_world`; `/tmp/claude/game-engine-perf/empty-fps-graph-2246158.webp` shows the resulting solid red graph. Commit `cc5780a8` makes all overlay visibility writers stage-aware: Empty keeps visible FPS text while the graph remains disabled, and Character/later stages restore it. `/tmp/claude/game-engine-perf/empty-fps-graph-options-2283621.webp` confirms the graph is absent. Its 9.80%-at-9.95-FPS result is historical capped data, not a CPU baseline or authorization. `281d291a` removes forced Empty pacing; canonical retirement and pending uncapped Green status: [[procedural-cloud-regeneration#strict-empty-pacing-retirement]].

## Known Issues

**Hotreload frame stability**: on Dioxus hotreload, changed static attrs become dynamic, producing a new `Template` that doesn't match the old one. `diff_node` tears down and rebuilds the entire frame tree, making cached frame IDs stale. Fix: replace `templates: Vec<Template>` with `HashMap<TemplateGlobalKey, Template>` in `GameUiRenderer`. See [hotreload-frame-stability.md](../../hotreload-frame-stability.md).

**EditBox focus visual**: nine-slice center part only covers the interior (inset by `edge_size`). Border textures have transparent inner areas, creating a gap between center fill and border line. WoW solves this with `backdropColor`; current approaches either produce square corners or leave unfilled strips. See [editbox-focus-texture-swap-2026-04-06.md](../../editbox-focus-texture-swap-2026-04-06.md).

## Sources

- [Authored template contract](../../specs/ui-template-generics.md) — ordered scope, supported modes and native proof boundary.
- [Native image-part projection](../../../godot/rust/src/ui/parts.rs) — typed texture/button material selection.
- [Shared row authoring](../../../godot/ui-model/src/selection_list.rs) — source templates and per-region mode declarations.
- `../../data/diagnostics/npc-motion-20260909/target-camera-final.txt` — focused world-camera selection proof
- [ui-addon-architecture.md](../../ui-addon-architecture.md) — widget types, layout system, addon WASM design, wow-ui-sim parity
- [login-ui-porting.md](../../login-ui-porting.md) — nine-slice editboxes, anchor layout, y-offset convention
- [hotreload-frame-stability.md](../../hotreload-frame-stability.md) — template key bug, fix approach
- [ui-automation-debugging.md](../../ui-automation-debugging.md) — JS automation API, debug scripts
- [editbox-focus-texture-swap-2026-04-06.md](../../editbox-focus-texture-swap-2026-04-06.md) — focus visual problem, core nine-slice gap issue
- [inworld-unit-frames-reference.md](../../inworld-unit-frames-reference.md) — Retail PlayerFrame/TargetFrame XML reference
- [wow-ui-sim-layout-spec-2026-03-31.md](../../wow-ui-sim-layout-spec-2026-03-31.md) — exact pixel geometry for frames and tabs
- [nameplate-research-2026-03-27.md](../../nameplate-research-2026-03-27.md) — nameplate design research
- [keybindings-scope.md](../../keybindings-scope.md) — bindable vs fixed inputs
- [in-world stage gating](../../../src/game/state/inworld_scene_stage.rs) — cumulative stage predicates
- [toolkit resource gates](../../../src/main.rs) — pre-`Ui` processing/render/text resource configuration
- [cursor and panel-style gates](../../../src/app_setup.rs) — pre-`Ui` startup/update registration
- [ui-toolkit processing gate](../../../../ui-toolkit/src/plugin.rs) — registry/layout/input/render schedule boundary
- [atlas source mapping](../../../../ui-toolkit/src/atlas.rs) — explicit file versus FileDataID-backed atlas ownership
- [atlas loading](../../../../ui-toolkit/src/render_texture.rs) — resolver-backed CPU decode, crop materialization, and cache behavior
- [engine BLP resolver](../../../src/app_setup.rs) — local CASC-backed `GameBlpLoader::ensure_texture`
- [character-creation icon metadata](../../../src/scenes/char_create/data.rs) — authored race/class FileDataIDs
- [character-creation icon widgets](../../../src/ui/screens/char_create_component/char_create_widgets.rs) — `texture_fdid` registry authoring
- [character-creation icon regressions](../../../tests/unit/charcreate_icon_source_tests.rs) — listfile, decode, and native-content coverage
- [shared appearance payload](../../../../shared-protocol/src/components.rs) — core selectors plus disjoint authored option/choice selections
- [appearance consumer adapters](../../../src/barber_shop.rs) — barber snapshot ownership after additional selections
- [character-creation spec](../../specs/character-creation.md) — full-customization contract and current gaps
- `../../data/diagnostics/warnings-charselect-style-20260912/atlas-provenance.json` — DB2 member-to-atlas FDID evidence
- [visibility and alpha propagation](../../../../ui-toolkit/src/registry.rs) — conditional derived-state repair and single-pass `set_hidden` traversal
- [registry mutation and removal cleanup](../../../../ui-toolkit/src/registry.rs) — unchanged-write retraction and removed-ID focus cleanup
- [UI lifecycle resolution](../../../../ui-toolkit/src/plugin.rs) — EventBus listener teardown before native despawn
- [UI layout invalidation spec](../../specs/ui-layout-invalidation.md) — invalidation contract and scope
- `../../data/diagnostics/ui-layout-dirty-20260909/verification/toolkit-report.md` — 14 focused toolkit regressions and mutation audit
- `../../data/diagnostics/ui-layout-dirty-20260909/engine-addon/green.log` — 7 addon integration tests
- [nameplate visibility synchronization](../../../src/rendering/ui/nameplate.rs) — per-Update HUD visibility writes and change detection
- `/tmp/claude/game-engine-perf/pre-ui-empty-508891a6-live.json` — machine-side connected empty-stage relaunch proof

## See Also

- [[cage-capture-resolution]] — verified window/framebuffer dimensions and offline PlayerSpellsFrame visual proof.

- [[ui-frame-order]] — implemented shared plugin preparation, unchanged standalone setup, named scheduling sets and verification boundaries

- [[networking]] — login auth flow feeds into UI state transitions
- [[rendering-pipeline]] — UI renders on top of 3D scene
- [[procedural-cloud-regeneration]] — empty-stage performance investigation and machine-side relaunch proof; human visual gate pending
- [[world-builder]] — diagnostic sidebar built on Screen, SharedContext, and FrameRegistry
- [[asset-pipeline]] — local listfile and CASC resolution for authored UI FileDataIDs
- [[npc-motion-validation]] — revision-pinned world-picking and `--no-ui` policy evidence
- [UI layout invalidation spec](../../specs/ui-layout-invalidation.md) — explicit geometry invalidation contract
- [[quest-ui]] — native quest windows and low-FPS input/capture diagnostics
- [[calendar-panel]] — Forever-only native CalendarFrame and server-snapshot display


## Historical raster FontString allocation — 2026-10-18

FontStrings use the toolkit's pure `resolve_font_lines` for intrinsic height and native baseline/advance. It rounds nominal height times physical pixels/UI once (half up,2–32px), converts back, adds ceil-rounded nonnegative spacing between lines only, and derives the baseline from unrounded face ascender/descent. `font_lines.rs` reads hhea via already-locked skrifa and caches private FontFile resources per font/request/scale; cache ascent/descent changes do not mutate shared button/edit fonts. Canvas-scale changes invalidate projected text. FontString source spacing defaults0, not Godot's themed3. Native positive gaps truncate to an integer: `FONT_POSITIVE_SPACING_GAP_TRUNCATION` remains named (spacing1 at1080 loses0.422222UI/gap), with no per-line drawable. Current census:9 projection dumps/635 unspecified fields, no authored positive source value; ReadyCheck explicitly0.

At1080,p=1.40625, nominal12 allocates17px/12.088889UI, baseline14px/9.955556UI. ReadyCheck two lines allocate24.177778UI from source y37; the pre-policy baseline kept buttons y60/frame100. The later [user no-overlap policy](group-frames.md#readycheck-body-no-overlap-project-policy--2026-10-18) grows only extra actual line allocation. Allocation exceeds the23UI source space by1.65625px; `READY_CHECK_MULTILINE_BODY_BUTTON_COLLISION_SOURCE_EQUIVALENT` records source-equivalent geometry, not a pending geometry fix. [Source audit and Retail70448 ink limit](group-frames.md#readycheck-source-equivalent-multiline-overlap--2026-10-18). Old arbitrary negative-gap squeezing and shadow-height reservation are removed; finite rectangles select lines, not clip glyph pixels. Existing integer `Label.get_line_height` is diagnostic only; actual font cache/character bounds and toolkit allocation are fractional.

Historical Cataclysm/Wrath behavioural prose is the approved clean-room contract; cited historical sources were not opened/reconstructed. Retail70448 remains unverified (`FONT_LINE_HEIGHT_PARITY`). Toolkit RED0233f66 (six genuine failures)→GREENc2f3629 (seven pass); native process RED e3ec8cd2a observes15UI/12UIbaseline rather than12.088889/9.955556. Paired gate rl564 passed toolkit all/fmt, whole ui-model and engine focused filters/fmt; toolkitc2f3629 and engine79e1503fc landed. Native measurement below is not layout acceptance or implied by the mechanism probe's3.3e−7px precision. [ReadyCheck state](group-frames.md#font-line-height-parity-read-only-pipeline-audit--2026-10-18).

Post-gate native binary SHA256 `1ab57cf244361ecb07b320c0ea7ed93a2ec8d8f3555856211cbe1fa4088fe260` ran both skins at1920×1080/Vulkan,11 phases each, `ALL_CASES_DONE22/22`, exit0/no Godot errors. Full panel/body-union glyph/shadow/combined scans stayed strictly inside their boundaries; every isolation restored exact original RGBA. Both skins have identical signed clearances to button top568.125px: ordinary one-line glyph+15.125px, shadow/combined+13.125px; two-line glyph−3.875px (bottom572), shadow/combined−5.875px (bottom574). The previous spacing-only result was−10.875/−12.875px:7px improvement, not clearance. Body is17/34 physical pixels, font baseline14px; nominal12/frame100/button geometry unchanged. `READY_CHECK_MULTILINE_BODY_BUTTON_COLLISION_SOURCE_EQUIVALENT` records the accepted source-equivalent residual; Retail70448 ink equality requires a real same-case capture. Supplied account context, not authenticated Retail or hardware audio. Window and own slice were released immediately.

Evidence: `data/diagnostics/ui-questlog-raster-lines-2026-10-18/native-raster-{command,receipt,summary,release}.json` plus log;22 original PNGs and66 strict isolation crops at `/syncthing/AgentShared/2026-10-18/ui-questlog-raster-lines/native-raster/`. Representative originals `{modern,forever}-1-actual3.png`, `-4-actual6.png`, `-0-continent-raid.png`; corresponding `-unoccluded/-glyphs/-blank` crops preserve occluded ink. Both actual3 panel/unoccluded/glyph crops were inspected.
