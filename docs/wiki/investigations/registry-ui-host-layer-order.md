# RegistryUi popup host-layer order

This records why a shared context menu could render below HUD content in another `RegistryUi`, and the cross-host ordering fix. [Menu contract](../../specs/menu-primitives.md).

## Root cause

VERIFIED: Native projection ranks frames within one `RegistryUi`, but each `RegistryUi` owns a Godot `CanvasLayer`. A `FULLSCREEN_DIALOG` frame rank in one host cannot outrank a `MEDIUM` frame in a different host whose `CanvasLayer.layer` is higher. The self menu could therefore sit below the action bar or compact party frames even though its local frame stratum was higher.

## Fix

VERIFIED: `canvas_layer_order::canvas_layer` adds 256-wide bands to each host's base layer, using its highest visible frame stratum: `Fullscreen`, `FullscreenDialog`, then `Tooltip`. Hidden popup frames do not promote their host. Existing base-layer offsets remain in place.

VERIFIED: `RegistryUi::sync_model` recalculates the layer after screen state sync, so opening and closing a menu changes the host layer. Base-layer changes recalculate it too. Window-stack reorders refresh Godot's canvas and picking order without replacing the calculated layer.

## Verification

VERIFIED: `godot/rust/src/ui/canvas_layer_order.rs` tests assert that a `FullscreenDialog` menu host is above action-bar and compact party-frame hosts, that a hidden menu does not promote its host, that tooltips remain above menus, and that adjacent strata bands dominate the current host-layer range. The focused target passes 3/3 tests.

VERIFIED, LIVE: The private Forever capture shows the current self menu near the action bar. The supplied reference depicts a Target Marker submenu that is absent from this branch; the current live menu lists markers inline. The interim crop is `/syncthing/AgentShared/2026-11-13/menu-strata/after-current-inline-markers-3x.png`.

BLOCKED, FINAL CAPTURE: The requested submenu crop depends on engine commit `6cf86c34e` reaching local `master`. The final submenu capture is not complete; do not treat the inline-menu crop as a substitute.

## Sources

- [Shared menu contract](../../specs/menu-primitives.md) — required popup order.
- [Menu primitives](../systems/menu-primitives.md) — shared popup construction and within-host ordering.
- [CanvasLayer strata mapping](../../../godot/rust/src/ui/canvas_layer_order.rs) — cross-host layer calculation and tests.
- [RegistryUi synchronization](../../../godot/rust/src/ui/mod.rs) — layer refresh after state sync.
- [Window stack](../../../godot/rust/src/window_stack.rs) — layer-order refresh after host restacking.

## See Also

- [[menu-primitives]] — shared menu and dropdown behavior.
