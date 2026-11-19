# Retail footstep volume

A Windows Production report at `c103f462c` described loud footsteps while walking in rainy Survival Elwynn. VERIFIED in the baseline source: the local footstep path used a filename-selected recording and a fixed Walk or Run gain, not the authored SoundKit. Rain did not select its clip. Which sound the Windows player heard is UNVERIFIED.

## Root cause

- VERIFIED, engine source: client tick → selected local `WorldUnits` model's `footstep_phase()` → one `FootstepPhaseTracker` observation → catalog guessed from FDID path/race/terrain words → `AudioStreamPlayer3D`. The native animation sound dispatch accepted `$SCD`, `$CSS` and `$CAH`, not `$FSD` or `$FL0`/`$FR0`. There was no parallel animation footstep trigger. The observer could emit at the beginning of a gait (before contact) or advance in half-cycles, not at contacts.
- VERIFIED, engine source: voiced linear gain was `0.85 × Effects × Master` for Walk, `1.0 × Effects × Master` for Run. `SoundKit` and entry metadata were absent from this path. Godot applied default camera-dependent 3D attenuation, not the authored distance fields. The effects slider was not bypassed, and those same settings already govern melee effects.
- VERIFIED, Retail 12.1.5.70688 image: registration at `0x141aeb7a2`/`0x141aeb7d4` sends the same default string `1.0` to both Master and SFX, and Ambience is `0.6` (`0x141aeb85e`). Gethe `Blizzard_SettingsDefinitions_Shared/Audio.lua` binds the controls to the CVars but does not set the defaults. Native brand defaults in the reported engine were `1.0 / 0.8 / 0.3`, so the SFX default was already lower, not the cause. This fix does not rewrite players' volume settings.
- VERIFIED, Retail 70688: the local call chooses the SFX category (bus enum 0; `0x141aed7ef` → `0x141ad8715`); Master and SFX callbacks set enums 22 and 0 (`0x141aea880`, `0x141aea8b0`). At `0x141aeb91e`–`0x141aeb938`, registration passes `Sound_ListenerAtCharacter`, its description `lock listener at character`, and default string `1` (`0x143f9424c`, in R9). It writes the returned CVar to `0x144adb878` at `0x141aeb96b`.
- VERIFIED, Retail 70688: the footstep caller at `0x142147cb2` enters `0x141aed720`. That routine retains the incoming contact position in RBX (`0x141aed74c`), compares both GUID halves against the local player's GUID (`0x141aed814`/`0x141aed81d`), and tests that CVar (`0x141aed823`–`0x141aed833`). Only a local match with the CVar enabled clears RBX (`0x141aed84a`). At `0x141aed873`–`0x141aed87d` it passes RBX as the position to `0x141ac0110`, whose `0x141ac032a` test skips the XYZ copy when null. A nonlocal or CVar-off call retains the position. This establishes no world emitter for the default local step, not Retail output levels or every downstream DSP stage.
- VERIFIED, source rows from `data/db2/active` (12.1.5.70448) and the Elwynn tile: `GroundEffectTexture` 757 has `Sound=5`, which is **TerrainType 5** (Grass), not **TerrainTypeSounds 5** (Wood). `TerrainType.SoundID=6`; Human HD `CreatureSoundData` 49 and 50 select key 7, so `FootstepTerrainLookup` 163 chooses 42567 for dry contact or 42787 for splash. Terrain type 8 is Soggy and independently resolves to 43088 (same 0.2 kit gain); rain does not substitute that type. Retail reads the two-bit cell MCLY selection (`0x141c04c60`, `0x141bc7438`) and retries type 0 when the chosen kit ID is zero (`0x141aed770`).

## Corrected path

The selected M2 Walk 4 in the local Human Male HD asset has `$FSD` at 233 and 733 ms (1,000 ms cycle); `$FL0`/`$FR0` at 266/766 ms are not a second audio trigger. Only `$FSD` crossings in the selected movement clip feed local sound. The ADT cell's authored ground type, or the current WMO root material policy, joins with the model's `CreatureSoundData`; the kit selects one frequency-weighted file. Its linear gain is `VolumeFloat × entry Volume × Effects × Master`. Apply pitch variation only when SoundKit flag `0x400` is set. The kit's distance bounds apply to spatial playback; the default local path is 2D. Active WMO triangle selection and exact Retail liquid contact are not verified.

| 70448 reference | VolumeFloat × selected entry Volume | Distances |
| --- | ---: | --- |
| Human grass 42567 / entry 90563 / FDID 1010927 (19 variants) | 0.2 × 1 | 2–30 yd |
| Medium swing 235 / entry 134311 / FDID 1302605 | 0.199526235 × 1 | 5–20 yd as authored; reference clip rendered 2D |
| Elwynn ambient 130140 / entry 410564 / FDID 2843062 | 0.1 × 1 | 8–45 yd as authored; reference clip rendered 2D |

At the engine's 1.0/0.8/0.3 Master/SFX/Ambience settings, before spatial and zone processing, the source gains are 0.16 for grass, 0.15962 for the swing, and 0.03 for ambience. With Retail's default sliders they are 0.20, 0.19953 and 0.06: grass is +0.02 dB relative to the swing and +10.46 dB relative to ambience at that stage. These are gain ratios, not measured loudness ratios. At identical engine sliders the footstep emitter gain changes 0.68 → 0.16 (−12.57 dB), before the old position attenuation.

The terrain adapter reads `GroundEffectTexture.Sound` from the same active DB2 projection as the other joins. The cached raw WDC5 shortcut accepted a different packed layout under a recognized hash and returned 0 for real Elwynn effect 505. The first patched client used default kit 42565 as a result. The active CSV gives 5 for that record; a regression reads the extracted Elwynn split ADT through the terrain adapter.

## Matched 10-second audio captures

VERIFIED on the native Linux Godot client on private UDP 5983, rainy Survival Elwynn, Forever UI: the same survivor held forward with Walk 4 from Godot X/Z `(−9188, −184)` for about 26–28 yards. Every sampled point was on authored effect 505 (`TerrainType 5`, ADT `31_49`). Baseline `c103f462c` emitted the grass-named FDID 540202 at gain 0.68, not a wood clip on this route. Patched `1493ee691` emitted kit 42567 variants at gain 0.16. The original Windows camera distance, recording and saved settings are unverified.

The fixture tapped the native footstep bus after Godot mixed the emitters, then added identical near-source references: ten evenly spaced medium sword swings and one Elwynn ambient loop. These references did not exercise combat or the zone's whole audio mix. RMS is over 441,000 stereo frames per stem (44.1 kHz float PCM); no amplitude normalization or device capture was used.

| Camera distance from feet | Footstep RMS before → after (dBFS) | Footsteps vs. swing (dB) | Footsteps vs. ambience (dB) |
| --- | ---: | ---: | ---: |
| Close, ≈3 yd | −49.16 → −52.87 (**−3.71**) | −17.81 → −21.52 | −4.72 → −8.50 |
| Default, ≈15.5 yd | −61.16 → −53.01 (**+8.15**) | −29.81 → −21.66 | −16.79 → −8.64 |

The swing reference measured −31.35 dBFS in all captures; ambience measured −44.44 to −44.37 dBFS. There were 20 → 21 emitters at the close pose and 18 → 20 at the default pose, with a one-second render stall in the latter baseline. The decoded legacy Ogg was −47.68 dBFS before emitter gain, versus −38.63 to −32.52 dBFS for the authored variants. INFERRED: clip levels and the removal of camera attenuation explain why the measured change is not the −12.57 dB gain change. The verified default-camera result is **louder**. The change corrects Retail data and local routing; it does not establish Windows loudness relief. Retail itself was not run.

## Other units and the Survival horde cue

VERIFIED in `c103f462c` source: `godot/rust/src/sound_client.rs:178` accepts only the footstep phase from `WorldUnits::local_footstep_phase` (`world.rs:2341`, by `local_player_id`) and requires a replicated `Player`. The M2 action allowlist in `animation/action.rs:35` does not include `$FSD`. There is no remote footstep emitter to stack, attenuate, or limit in this baseline path.

VERIFIED on that unchanged baseline at Three Corners, in rain: the camera was 15.63 yd from the stationary observer, which was dead and not released (shown in screenshots). Eight 10-second mixer windows had zero footstep player starts and zero nonzero footstep samples. The horde had 37–40 moving Walk 4 units beyond 30 yd in window 01. Within 30 yd it had 11–28 in window 04 and 16–29 in window 07. To count as moving, a unit had to change X/Z by more than one yard while sampled in Walk 4. This is a dead-observer measurement, not an alive-observer or ordinary-NPC control; the separate convoy attempt produced no qualifying walking NPCs.

VERIFIED in window 06: a single 2D horde alert (kit 1472, entry 2164, FDID 565186 `zombiepreaggro.ogg`) at source gain 0.552 accounted for the entire Master recording at **−32.40 dBFS RMS**, **−8.14 dBFS peak**. The live warning read “A horde moans 20 yards to the north.” `HordeNearby` goes through `talking_head.rs::receive_horde_nearby` → `sound_client.rs::play_world_sound_kit` → `sound_ui_kits.rs::UiKits::play_world`. That cue is one alert, not a voice per walker. The Windows report's sound remains unidentified.

VERIFIED in active 70448 rows: zombie displays 1200 and 10973 resolve through model 10778 and CreatureSoundData 167 to footstep selector 7. Grass lookup 163 selects dry kit 42567, with `MinDistance=2`, `DistanceCutoff=30`, `MaxInstances=0`. Displays 519, 646 and 829 resolve through model 45 and CreatureSoundData 4960 to selector 493; grass lookup 2071 selects kit 230140, with `MinDistance=5`, `DistanceCutoff=20`, `MaxInstances=4`. The values depend on the kit, not just `SoundType=3`. The binary has a positional distance-admission comparison (`0x141ac7360`/`0x141ac75d0`) and a separate bus-list count check (`0x141ac71ee`–`0x141ac72cc`). No Retail crowd playback or exact runtime per-kit cap behavior was measured. A silent remote stem in our baseline cannot test either rule in that client.

## Asset boundary

Native development may read local CASC; an extracted-only player needs `sounds/{FileDataID}.ogg`. The shared data lacked 2,292 of the 2,699 positive-frequency FDIDs in the authored footstep lookups, including all 19 for Human grass. The synced Retail 12.1.5.70961 install supplied the missing Oggs. The lead published them to canonical data; all 2,292 matched the staged SHA-256 manifest on November 19, 2026. The client code was not deployed.

## Sources

- `Wow70688.decrypted.exe` and `work/evidence/db2-store-map-70688.tsv` in the local Retail decompile project. Static disassembly, DB2 rows, `walk-rms.json`, PCM stems and Forever crops: `/syncthing/AgentShared/2026-11-19/footstep-volume/`.
- In the same evidence directory, `remote-baseline/remote-rms.json`, `remote-baseline/march/window-*.json`, the matching PCM and screenshots, and `remote-baseline/retail-listener-registration-and-position.log` separate the baseline live run from static Retail evidence.
- [Native footsteps contract](../../specs/footstep-sound.md), `godot/core/src/sound/footstep_kits_tests.rs`, `godot/rust/src/sound_footsteps.rs`.
- Gethe `Interface/AddOns/Blizzard_SettingsDefinitions_Shared/Audio.lua`; WoWDBDefs `CreatureSoundData`, `TerrainType`, `FootstepTerrainLookup`, `SoundKit`, `SoundKitEntry`.

## See Also

- [[sound]] — native routes, mixer and other SoundKit playback.
