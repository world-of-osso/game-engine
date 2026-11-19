# NPC nameplate height

The November 15, 2026 Survival WP5 capture (`03-wretched-ghoul-under-fire.png`) shows the Wretched Ghoul's bar crossing its model. The fault is in the world anchor shared by both skins, not in the Forever art or frame dimensions.

## Root cause and correction

VERIFIED: Survival Runner template 1502 uses display 829 → CMD 45 → M2 FDID 1574421 (`Ghoul2`). The old `GeoBox_5` value (1.87738 model units) placed the bar center at 1.689 yd after the 0.9 display scale. The model's `PlayerName` point is at bind-pose Z 2.19459, or 1.975 yd after scale. It is on an unanimated root Name bone on this model. The M2 render maximum (4.01736) and DB2 collision height (2.03128) are not the head point. The interim `max(GeoBox_5, attachment Z)` raised this Ghoul's anchor but incorrectly kept the taller geometry value for the Kobold.

For ordinary NPCs, both skins now select the M2 lookup entry 18 before considering the box. Its skeletal node supplies current world X, Y and Z through the normal render transforms. Only without that entry does the client add `1.05 × (max Z − min Z) × visible model scale` above the actor origin. If the box is inverted or vertically degenerate, use `1.05 yd × object scale`, not the display/model scale. Picking and the player anchor are unchanged.

| NPC | Entry → display → CMD → M2 FDID | CDI × CMD scale | Source | Bind-pose height at instance scale 1 |
|---|---|---:|---|---:|
| Wretched Ghoul | 1502 → 829 → 45 → 1574421 | 0.9 | `PlayerName` (18) | 1.97513 yd |
| Rotting Dead | 1525 → 1200 → 10778 → 1888300 | 1.0 | `PlayerName` (18) | 2.36111 yd |
| Stitched Horror | 8543 → 1693 → 10042 → 1598184 | 1.45 | `PlayerName` (18) | 5.49755 yd |
| Kobold Vermin | 6 → 10913 → 8379 → 1139464 | 0.7 | `PlayerName` (18) | 1.22410 yd |

## Retail 70688 byte trace

VERIFIED in `Wow70688.decrypted.exe` (SHA-256 `24e5d36d3059574fbde5606f7d061bbab7e61082e310b10861aa955d17a9c18e`):

| Step | Evidence |
|---|---|
| Nameplate world point | `0x142182cc6–0x142182cd8` loads the owner subobject and calls its slot `+0xc0`. At `0x142182d72–0x142182da8` its vector becomes the projection input. `C_NamePlate.SetNamePlateSize` is a separate frame-sizing path. |
| Unit dispatch | The NPC constructor writes secondary vtable `0x14419c4e0` at unit `+0x28` (`0x14205a748–0x14205a77b`). The display initializer stores the same subobject at display `+0x38` (`0x1420c35c7`). Slot `0x14419c5a0` points to `0x141f5ed00`, which adjusts `this` and calls primary slot `+0x80` (`0x1441ade98` → `0x1420b6840`). That forwards through unit display slot `+0x110`: constructor `0x142130e19` installs `0x1441b3d80`, and `0x1441b3e90` points to `0x142143980`. |
| Attached | `0x142143c67–0x142143c85` tests ID `0x12` through the M2 instance's `+0x238` and, on success, calls `+0x240` with that same ID. M2 vtable `0x14414b2d8` resolves those slots to `0x141995370` (range-check lookup and record) and `0x141995df0` (transforms the record using its bone and the model instance at `0x141995ee2`). The success arm returns without a box comparison. |
| Absent | `0x142143c87–0x142143cf2` gets the world origin and adds `1.05` times the result of `0x14214c8b0` to Z (`0x144377a30`: `0x3f866666`). The callback at `0x14217f610` supplies the active model-data box or looks it up via `0x142069040` → `0x140360ad0`; `0x14012ef14` registers that DB2 store as `CreatureModelData`. The first six floats are `GeoBox`; `0x14214c8dd–0x14214c94f` checks each min/max pair, subtracts Z at `+0x08` from Z at `+0x14`, then multiplies by unit display scale (`+0x78` → `0x1421391b0`). |
| Unusable box | A null, inverted or negligible box takes `0x14214c8cd` or `0x14214c923` → `0x141f5ed80`. This reads the object-side scale (`display +0x68` times owner-subobject `+0x30`), without the CDI/CMD factor used by the box-height path. The caller still applies `1.05`. The vertical cutoff is `2⁻²²` at `0x1443771e8`. |

The rule above is for the ordinary loaded-NPC path. Retail separately handles missing model instances (zero vector at `0x142143cf7`), local-player and camera-related positions, and an animation-flag-gated attachment 29 override (`0x142143bf8–0x142143c41`). This change does not add those paths. The non-unit `CObjectDisplay` method at `0x142182880` has a different `1.25` fallback; it is not the NPC rule.

## Cache and verification

- The display cache now stores nullable `model_box_height` from all six `GeoBox` components, not the old `model_top_z_milli`. Rebuild the cache with the existing creature-display importer before pairing it with the new client. An old cache is not interpreted as the new field. The regression imports the real DB2 CSVs into a private cache without modifying shared data.
- The regression also checks two real records without attachment 18: display 16990 has an ordered box (CMD 2306; height 2.55761 × 1.5 × 1.05 = 4.02824 yd), and display 17010 has an inverted box (CMD 2307; 1.05 yd at instance scale 1 even though its display scale is 0.1).
- Historical live proof: the earlier revision `072930829` showed display 829 at 1.975132 yd on the Forever client, private UDP 5888. That revision projected a vertical-only point; it is not a pixel test of this follow-up's full posed vector. Its 3× crop is `/syncthing/AgentShared/2026-11-18/ghoul-nameplate/wretched-ghoul-forever-3x.png` (762×348). Logs and the full frame: `/home/osso/.worktrees/logs/ghoul-nameplate-5888/`.

## Sources

- `game-server-s19/data/world.db`, `content_creature_template_model`, entries 1502, 1525, 8543 and 6; `server-survival/src/zombies/{population,tuning}.rs` — deployed model selection and instance scales for the private-server repro.
- `data/db2/active/{CreatureDisplayInfo,CreatureModelData}.csv` (12.1.5.70448) and the six M2 assets named in the table and fallback test — provisioned model and display data.
- Retail `Wow70688.decrypted.exe` — the addresses above; local disassembly and table reads in `/home/osso/.worktrees/logs/ghoul-nameplate-5888/retail-followup/`. The local corpus's `C_NamePlate-001.cpp:446–490` covers separate frame dimensions.
- [Source selection](../../../godot/core/src/game/creatures/creature_display_data.rs), [display cache](../../../godot/core/src/game/creatures/creature_display_cache.rs), [visual construction](../../../godot/rust/src/world_models.rs) and [projection](../../../godot/rust/src/nameplates.rs) — importer and runtime roles.
- [Data-backed regression](../../../godot/core/tests/npc_nameplate_height.rs) — four named displays and both fallback controls.

## See also

- [[nameplate-design]] — plate layout and visibility.
- [[character-rendering]] — NPC appearance and the visual root.
