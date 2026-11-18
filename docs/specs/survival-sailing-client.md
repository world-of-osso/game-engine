# Survival sailing in Forever

The Westfall wreck and its repaired transport are live, collidable game objects. The boat does not replace the standard continent's taxis, boats or zeppelins. Server contract: game-server `docs/specs/survival-mode.md` §17.

## What it must do

- [ ] Show each hull's installed WMO with its current pose and right-click interaction. Show the active repair stage on the player cast bar; Escape cancels through the server.
- [ ] Draw the repaired transport's authored default WMO doodad set, including sails and cabin fittings. Use its group vertex lighting and authored interior ambient; follow the hull pose without changing rider collision.
- [ ] At the helm the existing Retail OverrideActionBar replaces the ordinary action bar, with Ahead, Astern, Port, Starboard, Cast Off/Anchor and Leave. Show boat speed, not the standalone character XP strip or the regular player frame. Movement bindings steer without walking the pilot through the deck. Outside the helm, passengers can walk the deck and stairs without taking control.
- [ ] The rendered boat, local passenger and fixtures use the same interpolated pose, including during a turn. A stopped packet stream cannot coast on the client past the last server pose.
- [x] Going down the authored aft stairs retains the ship frame while the survivor's feet still have deck support, even when a stair edge hides the landing from the centre floor ray.
- [ ] The ordinary WP10 build preview and storage panel work on ship support. While aboard, the drawer identifies the transport instead of asking for a land Claim Stake. Server validation decides whether the item can be placed.

## How it works

- [Shipboard bases in Westfall](../wiki/systems/survival-bases.md#shipboard-bases-in-westfall) — transport frame, stair support and WP10 integration.
- [Vehicle presentation](survival-npcs-client.md) — Retail OverrideActionBar, reused for the helm.
- [WMO floor collision](wmo-floor-collision.md) — existing authored hull collision in the player's movement and camera.

## Implementation inventory

- `godot/rust/src/{transport_gameplay,transport_motion,game_objects}.rs` — rendered frame and local passenger/fixture carry.
- `godot/ui-survival/src/sailing.rs` — helm actions and cast state.
- `godot/rust/src/{account_survival_npcs,survival_npcs,survival_bases}.rs` — wire adapter, vehicle bar and base UI.

## Tests asserting this spec

- `godot/rust/src/game_objects/transport_wmo.rs` — source-fixture checks for the default doodad set, sail transform and interior lighting inputs.
- `godot/ui-survival/src/sailing.rs` — Retail action icon IDs, berth-dependent buttons and leave state.
- `godot/rust/src/transport_motion.rs` — interpolation and stopping on the authoritative frame.
- `godot/rust/src/transport_gameplay.rs` — footprint support at the Westfall stair edge without changing routed ships' contact rule.
- `godot/ui-model/src/survival_bases_tests.rs` — a shipboard drawer shows the ship rather than a land claim.

## Out of scope

Frigates, inland rowboats and a Lake Everstill route.
