# Survival bases (client)

How a survivor's bases reach the screen: the server's build list, claims and structures (shared-protocol `survival_wp10_messages.rs`, game-server WP10 `settlement/`) become a Retail-housing-style build mode, a placement preview in the world, cast-bar builds and a base panel with storage. The contract is [docs/specs/survival-bases-client.md](../../specs/survival-bases-client.md).

## Content

### Message path

`NetworkBridge` receives the nine server messages on the survival channel (`network/src/lib.rs`); `Account::receive_survival_bases` decodes them into `SurvivalBasesState` (ui-model), which keeps claims as the full set in view and structures as changes plus removals, the way the server publishes them. Requests leave through `Account::send_survival_base` on `SurvivalChannel`.

### Placement preview

The preview reuses the game-object model pipeline: `GameObjects::preview_visual(display_id)` asks the same `AssetLoader` placed objects use and returns a detached model (collision body freed, no pick area or emitters) once the model and its textures are published. The host hangs it under the client node at the WoW position converted `(x, z, -y)` and the same facing convention as placed objects (`facing + π/2`).

Validity runs `survival_placement_error` — the function the server runs — over the client's claims and structures and a ground sampler built on `TerrainGround` without game-object floors (the server's `GroundMap` has none either). Water comes from `TerrainGround::water_surface`. The overlay tint is one of two shared materials and is swapped only when validity changes, so moving the pointer costs a raycast and a node move, never a material.

### Gotchas

- HUD canvases are laid out in UIParent units (`UiParent::for_viewport`: height 768), not window size ÷ `effective_ui_scale`. Using the latter put the instructions off-screen and the JS "screen centre" click off-centre in the first live run.
- A `ButtonFrameTemplate` window (`window_chrome`) needs the portrait `metal_frame` style registered on its registry; `show_viewport_screen` does not register it and the projection logs `Unconverted native frame decoration: <prefix>NineSlice` and shows nothing. Host such windows with `show_quest_window`.
- The server's settlement tests write `ModeObjectUse` directly; the real path is `UseGameObject` → `npc_interaction::process_game_object_uses` → `ModeObjectUse`, proven by the live run.
- Structures carry the game-object name of their kind, so automation can use `quest interact --npc "Storage Chest"` to use the nearest one.

## Sources

- docs/specs/survival-bases-client.md
- game-server docs/specs/survival-mode.md sections 12, 17, 19
- Retail Blizzard_HouseEditor (BasicDecorMode, StorageFrame) and Blizzard_HousingControls XML
- Live proof data/diagnostics/survival-wp10-2026-11-15/

## See also

- [[survival-hordes]]
- [[survival-environment]]
