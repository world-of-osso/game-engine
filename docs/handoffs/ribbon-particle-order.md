# Single spell-model ribbon/particle ordering — blocked

2026-12-09. No renderer changes. The lead stopped implementation because the current pass contracts conflict with the requested ordering and preservation of world transparency and blend/depth behavior.

## Source and current contracts

- **VERIFIED reference:** WebWowViewerCpp `1a8cccbe`, `wowViewerLib/src/engine/objects/m2/m2Object.cpp:2105–2148` and `wowViewerLib/src/gapi/interface/sortLambda.h:3–29`, put both emitter types in one intra-model list and compare authored plane before distance. Retail cross-pass behavior is **UNVERIFIED**.
- **VERIFIED native ribbons:** `godot/rust/src/ribbons.rs:343–356` sets Godot material priority; `godot/shaders/m2_ribbon.gdshader:4–20` uses a spatial shader and a `source_color` texture. `godot/rust/src/assets/material.rs:98–121,382–396` selects blend, culling, lighting, fog, depth testing and depth writes from the material flags, including depth writes for transparent materials.
- **VERIFIED particle publication:** `godot/rust/src/particles.rs:431,640–681,746–769` appends quads to pools shared by model texture directory, FDID and emitter index, not model instance. `godot/rust/src/particle_composite.rs:125–232,277–307` publishes the latest pool buffers by node instance, collects visible pools per camera at `frame_pre_draw`, and supplies pool centers, blend and textures, without a model-instance draw key or authored plane in the draw dictionary.
- **VERIFIED particle execution:** `godot/rendering/particle_composite_effect.gd:53,103–131,245–278` runs after native transparency, sorts pools by distance, encodes scene color to gamma space, draws into a color-only framebuffer and decodes it. `godot/shaders/particle_composite.glsl.in:121,139–144,183–186` samples resolved scene depth without writing depth and outputs authored color for gamma-space blending.

## Options and tradeoffs

**INFERRED:** A priority remap or a second sorting list cannot interleave draws across these two fixed passes. For a native ribbon R, another transparent world draw W, and a composited particle P, the existing order can be R < W < P. A reversed authored order P < R closes a cycle if both world-relative relationships must stay unchanged.

| Option | Consequence (INFERRED from the contracts above) |
|---|---|
| Move mixed spell ribbons into the current particle pass | Changes ribbon-vs-world order, blend space, native lighting/fog and depth writes. A separate ribbon pipeline and linear-color phases could restore some per-draw semantics, but cannot restore writes and visibility during the completed native pass. |
| Move mixed spell particles into the native transparent pass | Changes particle-vs-world order and the current gamma-space blend, fog and resolved-depth behavior unless the native renderer gains equivalent support. |
| Integrate a shared ordered emitter list at renderer level | Requires a change to the pass architecture and an explicit contract for ordering against world draws; a reorder alone cannot preserve both conflicting relationships. |

Any common draw-list implementation also needs model-instance identity before particle pool merging; sorting pooled centers cannot establish per-instance ordering. Do not retain a parallel native priority route for the same moved ribbon draws.

## Remaining proof

No mixed fixture or live render was run. Existing ribbon and particle pixel fixtures prove their respective paths only. [Dark Harvest handoff](spell-visual-gap-work.md#ribbons-extra-texture-references) records real M2 5501324 and a visible plane-135 ribbon; it does not prove interleaving. Once the pass contract is resolved, test both authored plane orders and an equal-plane distance control with overlapping ribbon and particle pixels from one instance, then capture Dark Harvest in Forever. Assert the approved blend/depth behavior and steady-state rebuild counts. Do not include WMO portal visibility, liquid rendering or unrelated world transparency changes.
