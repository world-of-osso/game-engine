# Forever CharacterFrame Outer Metal Border

VERIFIED: A populated Forever CharacterFrame at 1920×1080 draws its outer right and bottom metal edges on current master. The live frame is 631×484; its PortraitFrame NineSlice is 646×508 at the expected position.

## Fix and scope

VERIFIED, CODE: Commit `10589f7f126de096dd86dccea5c9aa26ec33ac0c` makes every Forever CharacterFrame tab use `read_character_layout().size`. Before this change, tab selection could choose a different Reputation or Currency width. The commit is an ancestor of current master `167d3165563fb4bf8faa42fcab67553dbac3bcbc` and installed build `b1a8cb0ea031b6860eb48c95c5f308518e424583`.

VERIFIED, GEOMETRY: `MetalTopLeft::Portrait` uses Forever outsets `[13, 16, 2, 8]`. `metal_border` puts its NineSlice at `(-13,-16)` and makes it 15 px wider and 24 px taller than the frame. In the live capture, frame bounds are `(16,104)` / `631×484`; NineSlice bounds are `(3,88)` / `646×508`.

INFERRED, CAUSATION: The tab-dependent Forever shell width was the likely source of the reported edge loss because the outer NineSlice sizes from the shell. The full-width change removes that size transition, and the current live capture shows both edges. No pre-`10589` populated capture is available to prove the original failure mechanism.

## Live pixel proof

VERIFIED: The private-server character was a level-10 Human Paladin. The Forever UI showed `Holy Paladin`, Armor 53, and Stamina 555, with both Character and Reputation side tabs visible.

VERIFIED: Hiding only `CharacterFrameNineSlice` changed 4,499 pixels in the right-edge region and 8,140 pixels in the bottom-edge region, at a maximum RGB-channel delta above 0.005. The pixel report and nearest-neighbour crops are in `/syncthing/AgentShared/2026-11-13/character-frame/populated-holy-paladin/`; the evidence index is `/syncthing/AgentShared/2026-11-13/character-frame/README.md`.

VERIFIED, TREE: The capture used tree `ffcd0d19976cc85ab63a6e58ff7c8992b096b27c`, which has the same source tree as master `167d3165563fb4bf8faa42fcab67553dbac3bcbc`. The outer `quest_art.rs` and `panel_style_data.rs` paths are unchanged from `b1a8cb0ea`; the only CharacterFrame code differences are the helper and call for the separate Forever stats-pane inset border.

VERIFIED, DEPLOYMENT: The installed-build record `data/diagnostics/fps-windows-prod-2026-11-12/charselect-confirmation.json` reports engine commit `b1a8cb0ea` and unchanged installed hashes. Git ancestry confirms `10589f7f1` is included in that build.

UNVERIFIED: The user-supplied Windows screenshot's exact capture build. Its file mtime is `2026-11-11T20:35:43Z`, before commit `10589` at `2026-11-12T01:40:28Z`; file mtime does not prove capture time or binary revision.

## Sources

- [`character_frame/mod.rs`](../../../godot/ui-model/src/character_frame/mod.rs) — Forever tab sizing and CharacterFrame construction.
- [`quest_art.rs`](../../../godot/ui-model/src/ui/screens/quest_art.rs) — PortraitFrame NineSlice construction.
- [`panel_style_data.rs`](../../../godot/ui-model/src/ui/panel_style_data.rs) — Forever PortraitFrame outsets.
- [`character-frame.md`](../../specs/character-frame.md) — CharacterFrame contract.
- [Windows PROD installation record](../../../data/diagnostics/fps-windows-prod-2026-11-12/charselect-confirmation.json) — installed revision and runtime hash check.

## See Also

- [[forever-inset-frame-border-layering]] — separate stats-pane inset edge-layer defect.
- [[ui-system]] — registry artwork and NineSlice conventions.
