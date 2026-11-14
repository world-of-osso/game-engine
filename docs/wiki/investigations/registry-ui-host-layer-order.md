# RegistryUi popup host-layer order

This records why a shared context menu could render below HUD content in another `RegistryUi`, and the cross-host ordering fix. [Menu contract](../../specs/menu-primitives.md).

## Root cause

VERIFIED: Native projection ranks frames within one `RegistryUi`, but each `RegistryUi` owns a Godot `CanvasLayer`. A `FULLSCREEN_DIALOG` frame rank in one host cannot outrank a `MEDIUM` frame in a different host whose `CanvasLayer.layer` is higher. The self menu could therefore sit below the action bar or compact party frames even though its local frame stratum was higher.

## Fix

VERIFIED: `canvas_layer_order::canvas_layer` adds 256-wide bands to each host's base layer, using its highest visible frame stratum: `Fullscreen`, `FullscreenDialog`, then `Tooltip`. Hidden popup frames do not promote their host. Existing base-layer offsets remain in place.

VERIFIED: `RegistryUi::sync_model` recalculates the layer after screen state sync, so opening and closing a menu changes the host layer. Base-layer changes recalculate it too. Window-stack reorders refresh Godot's canvas and picking order without replacing the calculated layer.

## Verification

VERIFIED: `godot/rust/src/ui/canvas_layer_order.rs` tests assert that a `FullscreenDialog` menu host is above action-bar and compact party-frame hosts, that a hidden menu does not promote its host, that tooltips remain above menus, and that adjacent strata bands dominate the current host-layer range. The focused target passes 3/3 tests.

VERIFIED, MODEL: The `menu_primitives::` integration module passes 9/9, including both skins for row/icon/tick/highlight strata and Retail right-edge geometry. `unit_menu::tests::target_marker_choices_are_nested_in_retail_order` passes 1/1 and confirms the None slot metadata and action.

VERIFIED, LIVE UI TREE: The rebuilt private Forever client records the submenu root at `FULLSCREEN_DIALOG:60`, rows at `:61`, and labels, marker textures and highlights at `:62`. Marker textures are 16×16 at the row's right edge; each label ends at the same x coordinate. The None label reserves the empty slot and has no marker texture frame.

VERIFIED, LIVE CAPTURE: The after crop is `/syncthing/AgentShared/2026-11-13/menu-strata/after-self-menu-target-marker-3x.png` (1080×660), SHA-256 `90a2ca695da17b5309db6c57bb4f986943d97fc844bf9a3306528dd3376af411`. The supplied before crop remains `/syncthing/AgentShared/2026-11-13/menu-strata/before-self-menu-target-marker-3x.png`. The matching source screenshot and UI tree are under `/home/osso/.local/state/game-engine/menu-strata-2026-11-13/`.

VERIFIED, SCOPE: The submenu became available after rebasing on local `master` containing `6cf86c34e`; this branch changes only marker-row icon placement/slot rendering and leaves submenu choices, row kinds and actions unchanged.

## Sources

- [Shared menu contract](../../specs/menu-primitives.md) — required popup order.
- [Menu primitives](../systems/menu-primitives.md) — shared popup construction and within-host ordering.
- [CanvasLayer strata mapping](../../../godot/rust/src/ui/canvas_layer_order.rs) — cross-host layer calculation and tests.
- [RegistryUi synchronization](../../../godot/rust/src/ui/mod.rs) — layer refresh after state sync.
- [Window stack](../../../godot/rust/src/window_stack.rs) — layer-order refresh after host restacking.

## See Also

- [[menu-primitives]] — shared menu and dropdown behavior.
