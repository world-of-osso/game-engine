# Survival furniture interaction

The scavenging UI already displays a timed search action and opens a LootFrame or reports an empty container. A cupboard drawn as ordinary map scenery did not supply a target to those systems. The client now binds the server's `SurvivalFurniture` target to the actual model already in the scene.

## Content

An ADT doodad is looked up by MDDF unique ID; a WMO doodad is looked up by MODF unique ID and its original MODD index. Replication and scenery can arrive in either order. The binder retries on the scenery epoch or a changed target, not on steady idle frames. If either the server target or the world leaves, its pick area goes away. No extra model, mesh, or tooltip is drawn.

The ordinary world picker intersects the placed model and respects scenery visibility. The shared interaction cursor and use dispatch select the same proxy as for other gatherable scenery. Right-click, or left-click with the standard Controls option on, sends the existing `UseGameObject` request. The server alone owns range, line of sight, cast time, loot and depletion. No player text was added.

## Sources

- [Client spec](../../specs/survival-scavenging-client.md)
- [Furniture binding](../../../godot/rust/src/survival_furniture.rs)
- [World interaction](../../../godot/rust/src/merchant.rs)

## See Also

- [Survival farming and fishing](survival-fields.md)
