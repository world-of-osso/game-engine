# NPC nameplate height

The November 15, 2026 Survival WP5 capture (`03-wretched-ghoul-under-fire.png`) shows the Wretched Ghoul's bar crossing its model. The fault is in the world anchor shared by both skins, not in the Forever art.

## Root cause and correction

VERIFIED: `content_creature_template_model` maps the Survival Runner template 1502 to display 829. The display resolves to CMD 45 and M2 FDID 1574421 (`Ghoul2`). The old placement used the cached `GeoBox_5` (1.877 model units after milliyard rounding), projected on the unit's vertical axis. With CDI scale 0.9, CMD scale 1, and Survival instance scale 1, this put the bar centre at 1.689 yd above the actor's origin. The model's above-character point, M2 attachment 18, is at Z 2.19459, or 1.975 yd after scaling. It sits on the Name bone, a root bone with no animation tracks on this model. The whole-model render-header maximum (4.01736) would put the bar at 3.616 yd, well above the authored point. The collision height (2.03128) is also used by the Zombie, Stitched Horror, and Kobold source models and does not describe their heads.

The creature visual stores the higher of `GeoBox_5` and the authored above-character Z, on the same vertical axis as before. When a point is absent or lower, the geometry top still defines placement. This keeps the existing geometry bound for models like the Kobold, whose attachment does not sit above the bound. `plate_anchor` projects the point through the visual root: cached CDI × CMD scale and replicated `UnitScale` apply once each. This is a one-time calculation at model construction, including before template instantiation; pick geometry and player plates are unchanged.

| NPC | Entry → display → CMD → M2 FDID | CDI × CMD scale | GeoBox_5 / attachment Z (unscaled) | Old → new height (yd, instance scale 1) |
|---|---|---:|---:|---:|
| Wretched Ghoul | 1502 → 829 → 45 → 1574421 | 0.9 | 1.87738 / 2.19459 | 1.689 → 1.975 |
| Rotting Dead | 1525 → 1200 → 10778 → 1888300 | 1.0 | 2.03505 / 2.36111 | 2.035 → 2.361 |
| Stitched Horror | 8543 → 1693 → 10042 → 1598184 | 1.45 | 3.67413 / 3.79141 | 5.327 → 5.498 |
| Kobold Vermin | 6 → 10913 → 8379 → 1139464 | 0.7 | 1.99960 / 1.74871 | 1.400 → 1.400 |

## Retail comparison

VERIFIED: Retail FrameXML calls `C_NamePlate.SetNamePlateSize(namePlateWidth, namePlateHeight)` with frame dimensions only. Retail 12.1.5.70688's `ObjectDisplay_Nameplate.cpp` path supplies an independent per-object point: `0x142182cc6–0x142182cd8` obtains a vector from virtual slot `+0xc0`, copies it into the projection input at `0x142182d72–0x142182da8`, and calls the projection path at `0x142182f40`. UNVERIFIED: the native virtual implementation's rules for dimensions and attachments. The above-character slot is authored model evidence, not proof that Retail uses exactly this policy.

## Verification

- VERIFIED: `scripts/agent/agent-run ghoul-nameplate python3 scripts/engine-build.py --root /home/osso/.worktrees/game-engine-s2 --build-host native --test -p game-engine-core --test npc_nameplate_height` passed one test with all four real display/model pairs. The normal NPC's anchor stayed at 1.400 yd. The native debug extension built with no compiler warnings.
- VERIFIED: the Forever client on private UDP 5888 showed the same Survival display 829 and measured 1.975132 yd above the unit origin (visual scale 0.9, instance scale 1). The saved frame shows the bar above the ghoul's head. This verifies the captured pose, not every animation frame or a second skin. The client exited 0, and the private server stopped. The archived WP5 image is the before evidence; no matched before/after pose is claimed.
- Crop: `/syncthing/AgentShared/2026-11-18/ghoul-nameplate/wretched-ghoul-forever-3x.png` (254×116 source pixels, enlarged to 762×348). Logs and the full frame: `/home/osso/.worktrees/logs/ghoul-nameplate-5888/`.

## Sources

- `game-server-s19/data/world.db`, `content_creature_template_model`, entries 1502, 1525, 8543 and 6; `server-survival/src/zombies/{population,tuning}.rs` — the real zombie model selection and instance scales.
- `data/db2/active/{CreatureDisplayInfo,CreatureModelData}.csv` (12.1.5.70448) and `data/models/{1574421,1888300,1598184,1139464}.m2` — display scale, geometric bounds, collision bounds, and M2 lookup 18.
- [Core policy](../../../godot/core/src/game/creatures/creature_display_data.rs), [native visual](../../../godot/rust/src/world_models.rs), and [projector](../../../godot/rust/src/nameplates.rs) — model-space height, scale, and world-to-screen projection.
- [Retail FrameXML](https://github.com/Gethe/wow-ui-source/blob/live/Interface/AddOns/Blizzard_NamePlates/Blizzard_NamePlates.lua) `UpdateNamePlateSize`; local `wow-retail-decompile/work/decomp/12.1.5/src/api/C_NamePlate/C_NamePlate-001.cpp:446–490` and Retail image `Wow70688.decrypted.exe:0x142182c60–0x142183017` — frame dimensions and native world placement are separate.
- [Data-backed behavior test](../../../godot/core/tests/npc_nameplate_height.rs) — real display cache rows and parsed M2s for the four heights above.

## See also

- [[nameplate-design]] — plate layout and visibility.
- [[character-rendering]] — NPC appearance and the visual root.
