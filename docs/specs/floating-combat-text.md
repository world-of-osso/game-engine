# Floating combat text

World text floats over affected units. Retail `Blizzard_CombatText` separately draws messages for the local player. The engine uses the same behavior in Forever and Modern. See the [source audit](../wiki/investigations/floating-combat-text-parity.md) for Retail 12.1.5.70688 evidence, implementation decisions and capture limits.

## What it must do

### World text

- [x] Display the player's damage in white, irrespective of spell school. Use orange for owned melee and yellow for owned spells. Apply the world damage, periodic and respective pet switches to outgoing hits and avoidance; do not admit foreign units.
- [x] Show a player heal as a green `N` without a plus sign. Keep the amount independent of `overflow` for both heals and damage; never append the overkill/overheal column or subtract it from the displayed amount.
- [x] Show full decimal amounts, not `K` or `M` suffixes. By default, `breakUpLargeNumbers` groups en-US digits with commas, including numbers in world block and absorb labels. When off, it leaves the full digits ungrouped.
- [x] Display named avoidance outcomes, including Miss, Dodge, Parry, Block, Resist, Immune, Deflect, Reflect, Evade and Absorb. A fully absorbed numeric damage event displays `Absorb (N)`; partial absorbs contribute to the outgoing damage number. A blocked hit displays `N (Block)` with the native block style.
- [x] Use the style's own height and fade clock, not a shared 1.5-second lifetime. World crits use the same font as a normal hit, play the three-segment size ramp before the height floor, then settle. The CVar `WorldTextScale_v2` scales sizes; `WorldTextScreenY_v2` and `WorldTextCritScreenY_v2` offset placement, not font size.
- [x] Use cam-forward depth to size world text: larger near the camera, stable at 10–15 yards, decreasing to 60% of base by 30 yards, subject to the native 7-pixel guard before DDC conversion. Do not use the name-size setting or the name-sprite 1/d chain for numbers.
- [x] Non-crit text advances by its travel vector with a quadratic gravity term. The non-directional crit changes size but does not travel. The four slots are independent for each unit: reuse style 8 for spell crits, otherwise fill the first hole or replace the highest-index strictly smaller amount. This does not merge periodic records.
- [ ] Native direction-qualified movement, the clamp near the screen edges and crowded-text placement still need comparison against Retail. Do not use an artificial vertical ladder or substitute Wrath screen-rectangle packing without Retail evidence.

### Self frame

- [x] The self frame is off by default and independent of the outgoing switches. Show measured health effects as red melee damage or purple spell damage and green healing. Show a minus sign for ordinary damage and a plus sign for healing. Apply `breakUpLargeNumbers` to these amounts, but not to the raw values in the Lua damage-reduction branches. Allow friendly healer names per Retail's direct/periodic branches.
- [x] Avoidance and reductions have separate switches. Full absorb sends an Absorb word, including when the server sends zero damage and positive absorbed amount rather than a Miss record. A displayed partial reduction uses its trailer and reduction style; when hidden the Lua fallback retains the damage amount (or formats a noncritical melee block as `N (Block)`). Healing absorb is independent of the damage-reduction switch, including when no heal lands.
- [x] Standard text scrolls up or down over 1.9 seconds; fountain mode uses a 150 px arc. Fade starts at 1.3 seconds. Crits use StandardScroll with no travel; their integer heights grow from 30 to 60 at 50 ms, settle at 30 by 200 ms, then fade like other self messages. Bound the self frame to 20 messages.

## How it works

- [Source audit](../wiki/investigations/floating-combat-text-parity.md) — formula provenance, wire mapping and remaining gaps.
- [Spellbook and action bar](../wiki/systems/spellbook-action-bar.md) — the combat log events that feed the feature.

## Implementation inventory

- `godot/rust/src/combat_text.rs` — world event mapping, style table, slot admission and animation.
- `godot/rust/src/combat_text/incoming.rs` — self-frame messages, colors, scroll and crit/fade math.
- `godot/core/src/combat_text_options.rs` — Retail CVar-named options under `hud.combatText`, loaded on restart.
- `godot/rust/src/spells/floating_text.rs` — event routing and live world/screen label rendering.

## Tests asserting this spec

- `godot/rust/src/combat_text/parity_tests.rs` — outcome text, color, ownership, switches, overflow, both clocks, depth and slots.
- `godot/core/src/combat_text_options.rs` — deserialization defaults and persistence.
- `godot/tests/combat_text_capture.gd` — native labels, font, slot isolation, self-frame capacity and the 50-label update-cost probe. Preview events exercise the renderer but are not live gameplay proof.
- [Forever live check](../wiki/investigations/floating-combat-text-parity.md#engine-live-check--november-19-2026) — selected server events paired with 3× crops; not a Retail raster comparison.

## Known gaps (current cycle)

- [ ] Retail ordering for multiple simultaneous mitigation columns is unverified; no synthetic multi-trailer is displayed.
- [ ] Target-side shield application text needs a shield-added amount. It is not the heal-absorb field of a heal event. A distinct guardian color and upstream auto/tick coalescing remain unverified.
- [ ] Match final raster size and the directional/placement cases against a Retail recording. Source constants and Forever samples do not establish raster parity.

## Out of scope

- Additional `C_CombatText` notifications such as power, aura and honor, live CVar registry/settings, and non-roman localization.
