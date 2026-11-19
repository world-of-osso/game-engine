# Character Frame Model Hidden on Reopen

VERIFIED: A Forever Character frame can reopen with no visible player even though its offscreen viewport has a valid model. This is a panel draw-order bug, not an appearance, camera, equipment, or death-state change.

## Root cause and fix

VERIFIED: In the private Survival fixture, the initial open changed 18,946 composited pixels when the model view was toggled. On reopen the same viewport still contained a 275 px tall model, but toggling the live control changed zero screen pixels. The same-level race backdrop siblings were reinserted after the retained model control and covered it. Raising only the model host in the diagnostic restored 19,712 changed pixels without reloading the model.

VERIFIED: Mainline and Camelot `PaperDollFrame.xml` put `CharacterModelScene` at frame level 50 and `PaperDollItemsFrame` at 100, above the race backgrounds. The native UI flattens the items wrapper, so commit `1cbc56f04` assigns the authored level to each equipment slot. Both skins use these levels; the rendered reopen checks below use Forever.

## Proof and scope

VERIFIED: The deployed `15ea36c9d` fixture crop taken after Release Spirit shows the blank center, even though the old state probe reports a populated viewport. The branch regression samples the drawn screen with the model view enabled and disabled. It fails before the fix on a living reopen (1,182 first-open samples, zero on reopen). On native extension `1cbc56f04`, it passes for Survival (1,182/1,182) and standard gameplay (1,222/1,223), both using Forever and the same private server `f8f4de7ea8` with protocol `c3a2045`. The deployed reopen and corrected crops are in `/syncthing/AgentShared/2026-11-18/spellbook-dropdown/`.

VERIFIED: The thin gold rectangle in the deployed screenshot is a separate problem. It belongs to `DamageMeterFlareSkin`, not to any Character frame border. `718ca17a0` places the meter's normal HUD layer below the open panel. The back-mounted object was the stock of the equipped Snubnose Blunderbuss (item 156940, model FDID 145356); no equipment fix was made.

UNVERIFIED: The original user's character and steps. The fixture isolates a reproducible reopen case; it does not identify the exact path the user took.

## Sources

- [Character frame spec](../../specs/character-frame.md) — visible model, equipment order, and overlap contract.
- [`character_frame/mod.rs`](../../../godot/ui-model/src/character_frame/mod.rs) — authored model and flattened slot levels.
- [`preview.rs`](../../../godot/rust/src/character_frame/preview.rs) — retained model host and offscreen viewport.
- [`survival_character_sheet_live.gd`](../../../godot/tests/survival_character_sheet_live.gd) — first-open and reopen screen-pixel regression in both game modes.
- `Blizzard_UIPanels_Game/{Mainline,Camelot}/PaperDollFrame.xml` — `CharacterModelScene` and `PaperDollItemsFrame` frame levels.

## See Also

- [[ui-system]] — registry projection and draw order.
- [[forever-character-frame-outer-border]] — separate outer NineSlice verification.
- [[forever-inset-frame-border-layering]] — separate stats pane inset edge verification.
