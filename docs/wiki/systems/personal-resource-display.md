# Personal Resource Display alternate bars

The [Personal Resource Display spec](../../specs/personal-resource-display.md) defines the HUD contract. [Native HUD Edit Mode](native-hud-edit-mode.md#personal-resource-display-visibility) owns the visibility setting and preview.

## Server and client state

- **Stagger:** The server derives the unpaid pool from the remaining payments of its rolling periodic damage aura (124255). The aura sync cycle writes that amount to the existing owner-only `DerivedStats` component after periodic effects and procs. The character-stat rebuild preserves that field. The client uses maximum health as the denominator, not current health or the periodic aura icon. This matches Retail's separate `UnitStagger` input without adding fields to all replicated auras.
- **Ebon Might:** The client reads 395296 only when the player cast the aura on themself. It subtracts elapsed time from the received duration using the existing aura receipt clock. The display updates at whole-pixel intervals; it does not require a server message every frame.
- **Compatibility:** The `DerivedStats` wire layout hash changed from `0x319edded16591b2c` to `0x040c9527541f05d3`. For the paired source revision the aggregate component-layout hash changed from `0xbf4de727e6c7ce9f` to `0x74fd14059797c559`; the aggregate message-layout hash remained `0xe6bfa0a0e238de36`. Rebuild client and server together. `UnitAuras` did not change.

## Sources

- `game-server/crates/server-combat/src/auras/stagger.rs`, `auras/mod.rs`, `stats.rs`, and `sheet_visibility.rs`: rolling pool, publication, preservation and owner visibility.
- `shared-protocol/src/components/component_stats.rs` and `src/protocol/protocol_layout_tests.rs`: wire field and before/after layout proof.
- `godot/rust/src/targeting.rs`, `godot/rust/src/auras.rs`, and `godot/ui-model/src/ui/screens/personal_resource_display.rs`: native feed, local aura clock, and bar presentation.
- Gethe `live`: `Blizzard_PersonalResourceDisplay/AlternatePowerBars/{MonkAlternatePower,EvokerAlternatePower,DemonHunterAlternatePower}.lua` and `Blizzard_UnitFrame/Mainline/PowerBarColorUtil.lua`.
