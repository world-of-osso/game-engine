# M2 animation transform errors

Independent animation paths caused repeated transform errors in the Godot client. The fixes preserve authored data instead of filtering transforms.

## Sequence aliases

Karazhan Spectral Chef displays use human model `1011653`. Its skeleton sequence 208, index 45, has alias flag `0x40` and points to index 44, sequence 60. The old `wow-m2` parser treated alias offsets as the alias's own keys; malformed timestamps produced NaN bone translations. `wow-formats` revision `25f75bc` resolves alias chains for bone tracks and events, including external animation data. `godot/core/tests/m2_external_animation.rs` checks the real model and external animation `1013009`.

## Full bone overrides

In Stormwind Trade, effect model `5386951` exposed a separate zero-scale bone. Godot's `Skeleton3D` interpolated a full-weight global override, decomposing the zero basis into a quaternion and emitting errors. The pinned `scripts/godot/skeleton-full-override.patch` assigns the exact affine transform at weight 1; partial weights still interpolate. `godot/tests/skeleton_full_override.gd` checks zero scale, shear, and partial interpolation.

The Floodgate probe logged 17,412 zero-basis quaternion errors on `pr123391` and zero on the pinned `matlist-bonepose` build.

On the `matlist-bonepose` Godot pin with the alias fix, 90-second rendered samples at both locations showed zero non-finite and zero quaternion errors respectively. Chef displays 16524, 16525 and 16527 were requested. The samples did not independently confirm the active chef sequence or instantiate the specific Trade effect, so they do not prove those exact live states.

## Small, invertible WMO doodad bases — 2026-12-03

VERIFIED: in Murder Row (map 2813), the certification pose `(8690.38, 18.71525, 4928.71)` repeatedly panicked in `Basis::orthonormalized` via `animation/momentum.rs::VelocityTracker::change`. The WMO root FDID 5947465, MODF unique ID 66351889, contains MODD 332 (M2 FDID 196540) with authored scale 0.01360796578 and a nonzero global determinant 2.51987876e-6. The same root has MODD 337/452 (M2 4577977) with scales 0.02126157/0.01749995. The determinant assertion uses an absolute epsilon before scale removal; the transforms are invertible, not zero-scale bones.

The client-side [momentum sway](../../specs/momentum-sway.md) velocity projection now normalizes the basis columns before orthonormalization. It applies the orthonormal transpose to remove scale from the velocity without changing the authored placement. VERIFIED: six focused tests passed, including all three real MODD records and the MODF parent from terrain FDID 6127148; the same native extracted-only pose passed with 18,552 spawned objects, 57,712 visible meshes and zero panics (master debug baseline: 1,156 panics). Release baseline reproduced 1,496 panics; fixed release and broad landing gates remain lead-owned.

## Sources

- `godot/rust/src/animation/momentum.rs` and `momentum_tests.rs` — scale-independent velocity projection and real WMO placement regression.
- Slot diagnostics `data/diagnostics/murder-row-basis-2026-12-03/` — baseline backtrace, scene-tree basis census, and fixed native result.
- `godot/core/tests/m2_external_animation.rs` — real alias fixture.
- `scripts/godot/skeleton-full-override.patch` and `godot/tests/skeleton_full_override.gd` — full-weight correction and reproduction.
- `/home/osso/.worktrees/skin-receipt-staging/532-before-1793454345079974790.log` and `0-before-1793454457798529110.log` — sampled rendered runs.

## See also

- [Godot material update-list race](godot-material-update-race.md) — other patch in the same Godot pin.
- [Shared WoW formats](../systems/wow-formats.md) — parser ownership and engine pin.
