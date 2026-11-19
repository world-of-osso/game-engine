# Goldshire graveyard doodad collision

VERIFIED in local Retail Azeroth map 0: `azeroth_31_49_obj0.adt` (FDID 777833) places `westfallshed.m2` (FDID 190517, MDDF 356538) at WoW `(-9342.922, 161.066, 61.558)`. The adjacent `duskwoodhearse.m2` (FDID 189457, MDDF 353215) is at `(-9347.111, 157.854, 61.591)`. The local minimap tile matches the Goldshire road fork and the pond south of the graveyard. The MDDF stone fence, grave frames, tombstones and flagpole 353229 match the November 19, 2026 screenshot. Neither object is a WMO.

VERIFIED from MD20 arrays: the shed's eight hull vertices form ten faces, including eight slightly outward-leaning wall faces and two roof faces. The client already instantiates its hull for camera rays, but the player wall and step queries accepted only WMOs and live game objects. Terrain M2 hulls now join both queries through a separate layer. Elastic tree capsules keep the existing camera/flight policy; toggling a doodad's suppression removes both of its layers. Server walking uses a separate full-hull M2 bake, not the ground-support or visible LOS files.

## Sources

- [M2 collision contract](../../specs/m2-floor-collision.md)
- [Doodad bodies](../../../godot/rust/src/terrain/doodad_collision.rs)
- [Player wall query](../../../godot/rust/src/wmo/collision.rs) and [step clearance](../../../godot/rust/src/wmo/step_clearance.rs)
